import { listen } from "@tauri-apps/api/event";
import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type PointerEvent,
  type ReactNode,
} from "react";
import {
  captureRegion,
  chooseCaptureSlot,
  desktopUpdate,
  type DesktopView,
  type Destination,
  type Outcome,
} from "./capture";
import RegionOverlay from "./RegionOverlay";
import Settings from "./Settings";
import Icon from "./Icon";
import { reportActivity, type Activity, type Task } from "./activity";
import { exportFeedback, type ExportResult } from "./exports";
import { loadThumbnail } from "./thumbnail";
import { useActionFocus } from "./useActionFocus";
import {
  crossedDragThreshold,
  selectSlot,
  destinationHint,
  destinationSlot,
  type SelectionState,
  type SlotPress,
} from "./selection";
import { fitSlots, nextSlotIndex, previewFit } from "./layout";
import "./App.css";

type Entry = { token: string; width: number; height: number };
type SlotView = {
  slots: (Entry | null)[];
  revision: number;
  exportDirectory: string | null;
  defaultDirectory: string | null;
  warning: string | null;
};
type Confirmation = {
  title: string;
  button: string;
  screenshots: number;
  action: () => void;
};
const preview: SlotView = {
  slots: Array.from({ length: 5 }, () => null),
  revision: 0,
  exportDirectory: null,
  defaultDirectory: "Pictures",
  warning: null,
};
const emptySelection: SelectionState = { ids: [], anchor: null };

function withRefreshError(message: string | null, error: unknown) {
  const reason = String(error);
  return message && message !== reason ? `${message}\n${reason}` : reason;
}

export default function App() {
  if (new URLSearchParams(window.location.search).has("region")) {
    return <RegionOverlay />;
  }
  return <Picker />;
}

function Sheet({
  children,
  close,
  label,
  confirm = false,
}: {
  children: ReactNode;
  close?: () => void;
  label: string;
  confirm?: boolean;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const element = dialog.current!;
    element.showModal();
    return () => element.close();
  }, [label]);
  return (
    <dialog
      ref={dialog}
      className={confirm ? "confirmation" : "panel"}
      aria-label={label}
      onCancel={(event) => {
        event.preventDefault();
        close?.();
      }}
    >
      <div className="panel-title" data-tauri-drag-region>
        <h2>{label}</h2>
        {!confirm && close && (
          <button className="primary" onClick={close}>
            Done
          </button>
        )}
      </div>
      <div className="panel-body">{children}</div>
    </dialog>
  );
}

function Thumbnail({
  id,
  token,
  fit,
  report,
}: {
  id: number;
  token: string;
  fit: "contain" | "cover";
  report: (id: number, failed: boolean) => void;
}) {
  const [url, setUrl] = useState<string>();
  const [failed, setFailed] = useState(false);
  useEffect(
    () =>
      loadThumbnail(
        invoke<ArrayBuffer>("slot_thumbnail", { id, token }),
        setUrl,
        setFailed,
      ),
    [id, token],
  );
  useEffect(() => {
    if (!failed) return;
    report(id, true);
    return () => report(id, false);
  }, [failed, id, report]);
  if (failed)
    return (
      <span className="thumbnail-error">
        <Icon name="warning" />
        Preview unavailable
      </span>
    );
  return url ? (
    <img
      src={url}
      alt=""
      draggable={false}
      style={{ objectFit: fit }}
      onError={() => setFailed(true)}
    />
  ) : null;
}

function Picker() {
  const native = isTauri();
  const mac = /Mac/i.test(navigator.userAgent);
  const [view, setView] = useState<SlotView | null>(native ? null : preview);
  const [selection, setSelection] = useState(emptySelection);
  const [previewVersion, setPreviewVersion] = useState(0);
  const [failedPreviews, setFailedPreviews] = useState<number[]>([]);
  const [localBusy, setBusy] = useState(false);
  const rememberAction = useActionFocus(localBusy);
  const [nativeBusy, setNativeBusy] = useState(false);
  const [pending, setPending] = useState<Extract<
    Outcome,
    { status: "choosing" }
  > | null>(null);
  const choosing = useRef(false);
  const [committing, setCommitting] = useState(false);
  const desktopSequence = useRef(0);
  const loadSequence = useRef(0);
  const [settings, setSettings] = useState(false);
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const [details, setDetails] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [hasDropped, setHasDropped] = useState(false);
  const [layout, setLayout] = useState(() => fitSlots(5, 572, 90));
  const viewport = useRef<HTMLDivElement>(null);
  const grid = useRef<HTMLDivElement>(null);
  const toolbar = useRef<HTMLElement>(null);
  const restoreFocus = useRef<HTMLElement | null>(null);
  const focusSlot = useRef<number | null>(null);
  const inFlight = useRef(false);
  const press = useRef<SlotPress | null>(null);
  const suppressClick = useRef(false);
  const [{ message, issues }, setActivity] = useState<Activity>({
    message: "",
    issues: {},
  });
  const report = useCallback((task: Task, text: string, failed = false) => {
    setActivity((current) => reportActivity(current, task, text, failed));
  }, []);
  const previewWarning = failedPreviews.length
    ? `Preview unavailable for slot${failedPreviews.length === 1 ? "" : "s"} ${failedPreviews.join(", ")}. Check the original PNG and folder access, then choose Reload.`
    : "";
  const warning = [...Object.values(issues), view?.warning, previewWarning]
    .filter(Boolean)
    .join("\n");
  const count = view?.slots.length ?? 5;
  const occupied = selection.ids.filter((id) => view?.slots[id - 1]);
  const busy = localBusy || nativeBusy;
  const ready = native && !!view && !busy;
  const setup = native && !!view && !view.exportDirectory;
  const panel = details
    ? "activity"
    : setup
      ? "setup"
      : settings && view
        ? "settings"
        : null;
  const presented = useRef<{ slots: number; panel: string | null }>({
    slots: 5,
    panel: null,
  });

  const refresh = useCallback(async () => {
    if (!native) return;
    const sequence = ++loadSequence.current;
    let next: SlotView;
    try {
      next = await invoke<SlotView>("slot_view");
    } catch (error) {
      if (sequence !== loadSequence.current) return;
      setView(null);
      setSelection(emptySelection);
      throw error;
    }
    if (sequence !== loadSequence.current) return;
    setView(next);
    setSelection((current) => ({
      ids: current.ids.filter((id) => !!next.slots[id - 1]),
      anchor:
        current.anchor !== null && current.anchor <= next.slots.length
          ? current.anchor
          : null,
    }));
  }, [native]);

  useEffect(() => {
    if (!native) return;
    void refresh().catch((e: unknown) => report("storage", String(e), true));
    return () => {
      // Invalidate an in-flight bootstrap read when React tears down this effect.
      loadSequence.current += 1;
    };
  }, [native, refresh, report]);

  const reportPreview = useCallback((id: number, failed: boolean) => {
    setFailedPreviews((ids) =>
      failed ? [...ids, id].sort((a, b) => a - b) : ids.filter((i) => i !== id),
    );
  }, []);

  const applyDesktop = useCallback(
    (snapshot: DesktopView) => {
      const next = desktopUpdate(desktopSequence.current, snapshot);
      if (!next) return;
      desktopSequence.current = next.sequence;
      setNativeBusy(next.busy || next.refresh);
      if (next.busy || next.settings) {
        // A tray or shortcut capture has no initiating toolbar button.
        if (!restoreFocus.current) {
          const active = document.activeElement;
          restoreFocus.current =
            active instanceof HTMLButtonElement &&
            active.matches(".slot, .toolbar button")
              ? active
              : (toolbar.current?.querySelector<HTMLButtonElement>(
                  ".primary",
                ) ?? null);
        }
        setSettings(next.settings);
        setConfirmation(null);
        setDetails(false);
        if (press.current) suppressClick.current = true;
        press.current = null;
      }
      if (next.message) report("capture", next.message, next.error);
      setPending(next.pending);
      // The completion can arrive before React removes the old key listener.
      // Only a new destination session may unlock another submission.
      if (next.pending) choosing.current = false;
      setCommitting(false);
      if (next.selection) {
        setSelection(next.selection);
        focusSlot.current = next.selection.anchor;
      }
      if (next.refresh) {
        void refresh()
          .catch((e: unknown) => report("storage", String(e), true))
          .finally(() => {
            if (next.sequence === desktopSequence.current) setNativeBusy(false);
          });
      }
    },
    [refresh, report],
  );

  useEffect(() => {
    if (!native) return;
    let disposed = false;
    const apply = (next: DesktopView) => {
      if (!disposed) applyDesktop(next);
    };
    // Subscribe before reading the snapshot: native actions cannot be lost during bootstrap.
    const unlisten = listen<DesktopView>("desktop-state", ({ payload }) =>
      apply(payload),
    );
    void unlisten
      .then(() => invoke<DesktopView>("desktop_view"))
      .then(apply)
      .catch((e: unknown) => {
        if (!disposed) report("window", String(e), true);
      });
    return () => {
      disposed = true;
      void unlisten.then((fn) => fn());
    };
  }, [native, applyDesktop, report]);

  useLayoutEffect(() => {
    if (
      !native ||
      (presented.current.slots === count && presented.current.panel === panel)
    )
      return;
    presented.current = { slots: count, panel };
    void invoke("desktop_view", { layout: presented.current }).catch(
      (error: unknown) => report("window", String(error), true),
    );
  }, [native, count, panel, report]);

  useLayoutEffect(() => {
    const element = viewport.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) => {
      setLayout(
        fitSlots(
          count,
          entry.contentRect.width - 8,
          entry.contentRect.height - 8,
        ),
      );
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [count]);

  const run = async (task: Task, action: () => Promise<string | void>) => {
    if (inFlight.current) return;
    inFlight.current = true;
    rememberAction();
    setBusy(true);
    try {
      const result = await action();
      if (result !== undefined) report(task, result);
    } catch (e) {
      report(task, String(e), true);
    } finally {
      inFlight.current = false;
      setBusy(false);
      setDragging(false);
    }
  };

  const change = (
    action: () => Promise<void | boolean>,
    success: string,
    task: Task = "storage",
  ) =>
    run(task, async () => {
      let error: string | null = null;
      try {
        if ((await action()) === false) return;
      } catch (e) {
        // A failed sync or cleanup can follow a successful metadata write.
        error = String(e);
      }
      try {
        await refresh();
      } catch (e) {
        throw withRefreshError(error, e);
      }
      if (error) throw error;
      return success;
    });

  const chooseDestination = useCallback(
    async (slot: number | null) => {
      if (!pending || choosing.current) return;
      const sequence = desktopSequence.current;
      choosing.current = true;
      setCommitting(true);
      try {
        await chooseCaptureSlot(pending.capture, slot);
      } catch (error) {
        if (sequence !== desktopSequence.current) return;
        choosing.current = false;
        setCommitting(false);
        report("capture", String(error), true);
      }
    },
    [pending, report],
  );

  const deselect = useCallback(() => {
    const first = selection.ids[0];
    const slot =
      first &&
      grid.current?.querySelectorAll<HTMLButtonElement>(".slot")[first - 1];
    if (slot) slot.focus();
    setSelection(emptySelection);
  }, [selection]);

  useLayoutEffect(() => {
    if (panel || confirmation) return;
    const buttons = grid.current?.querySelectorAll<HTMLButtonElement>(".slot");
    if (pending) {
      if (!committing) buttons?.[0]?.focus();
      return;
    }
    if (!ready) return;
    const target = focusSlot.current
      ? buttons?.[focusSlot.current - 1]
      : restoreFocus.current;
    if (target?.isConnected && !target.matches(":disabled")) target.focus();
    else if (focusSlot.current || restoreFocus.current)
      toolbar.current?.querySelector("button")?.focus();
    restoreFocus.current = null;
    focusSlot.current = null;
  }, [pending, committing, ready, panel, confirmation, count]);

  useLayoutEffect(() => {
    if (panel || confirmation || (!pending && !selection.ids.length)) return;
    const keydown = (event: KeyboardEvent) => {
      if (
        event.defaultPrevented ||
        event.repeat ||
        event.isComposing ||
        event.metaKey ||
        event.ctrlKey ||
        event.altKey ||
        event.shiftKey ||
        (event.target instanceof Element &&
          event.target.closest(
            "dialog, input, textarea, select, [contenteditable]",
          ))
      )
        return;
      if (pending) {
        const slot = destinationSlot(event.key, view?.slots.length ?? 0);
        if (event.key === "Escape" || slot !== null) {
          event.preventDefault();
          void chooseDestination(slot);
        }
      } else if (event.key === "Escape" && !busy) {
        event.preventDefault();
        deselect();
      }
    };
    window.addEventListener("keydown", keydown);
    return () => window.removeEventListener("keydown", keydown);
  }, [
    panel,
    confirmation,
    pending,
    selection.ids.length,
    busy,
    view?.slots.length,
    chooseDestination,
    deselect,
  ]);

  const capture = (destination: Destination, button: HTMLButtonElement) => {
    if (!ready || setup) return;
    restoreFocus.current = button;
    void run("capture", () => captureRegion(destination).then(applyDesktop));
  };
  const changeCount = (count: number) => {
    if (!view || count === view.slots.length) return;
    const affected = view.slots.slice(count).filter(Boolean).length;
    const action = () =>
      void change(
        () =>
          invoke<void>("resize_slots", {
            count,
            revision: view.revision,
            confirmed: affected > 0,
          }),
        `Now showing ${count} slots.`,
      );
    if (affected)
      setConfirmation({
        title: `Remove slot ${view.slots.length}?`,
        button: "Remove slot",
        screenshots: affected,
        action,
      });
    else action();
  };

  const pointerDown = (event: PointerEvent<HTMLButtonElement>, id: number) => {
    if (event.button !== 0 || !event.isPrimary || (busy && !pending)) return;
    // WebKit can otherwise drop keyboard focus entirely on mouse-down.
    event.preventDefault();
    event.currentTarget.focus({ preventScroll: true });
    press.current = {
      x: event.clientX,
      y: event.clientY,
      id,
      pointerId: event.pointerId,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const pointerMove = (event: PointerEvent<HTMLButtonElement>) => {
    const start = press.current;
    if (!start || !crossedDragThreshold(start, event)) return;
    press.current = null;
    suppressClick.current = true;
    event.currentTarget.releasePointerCapture(event.pointerId);
    // A movement during destination choice must never replace a screenshot.
    if (pending || !ready || !view?.slots[start.id - 1]) return;
    const next = selectSlot(
      selection,
      start.id,
      { shift: false, toggle: false },
      true,
    );
    const ids = next.ids.filter((id) => view.slots[id - 1]);
    setSelection(next);
    setDragging(true);
    void run("drag", async () => {
      const dropped = await invoke<boolean>("drag_slots", { ids });
      if (dropped) setHasDropped(true);
      return dropped
        ? "Files offered to destination."
        : "Drag cancelled or rejected.";
    });
  };

  const save = () =>
    void run("export", async () => {
      let result: ExportResult;
      try {
        result = await invoke<ExportResult>("save_slots", { ids: occupied });
      } catch (error) {
        throw `Saved 0 of ${occupied.length} PNG${occupied.length === 1 ? "" : "s"}.\n${String(error)}`;
      }
      const feedback = exportFeedback(result);
      if (feedback.failure) throw feedback.message;
      return feedback.message;
    });
  const clear = () =>
    setConfirmation({
      title:
        occupied.length === 1
          ? `Clear slot ${occupied[0]}?`
          : `Clear ${occupied.length} screenshots?`,
      button: "Clear",
      screenshots: occupied.length,
      action: () => {
        focusSlot.current = occupied[0];
        void change(
          () =>
            invoke<void>("clear_slots", {
              ids: occupied,
              revision: view?.revision,
            }),
          "Selected screenshots cleared.",
        );
      },
    });
  const openSettings = () => {
    setDetails(false);
    setSettings(true);
  };
  const reload = () =>
    void run("storage", async () => {
      await refresh();
      // Retry even if a repaired preview kept its generation token.
      setPreviewVersion((version) => version + 1);
      return "Slots reloaded.";
    });

  const selected = occupied.length > 0;
  const keys = destinationHint(count);
  const saved = message.startsWith("Saved ");
  const status = warning
    ? (issues.export?.split("\n")[0] ?? "Needs attention")
    : saved
      ? message.split("\n")[0].split(" to ")[0]
      : "Details";
  const activity = (warning || message) && (
    <button
      className={`activity ${warning ? "warning" : ""}`}
      title={`Activity · ${warning || message}`}
      aria-label={`Activity details · ${status}`}
      aria-haspopup="dialog"
      onClick={(event) => {
        restoreFocus.current = event.currentTarget;
        setDetails(true);
      }}
    >
      <Icon name={warning ? "warning" : "info"} />
      <span>{status}</span>
    </button>
  );

  return (
    <main
      className={`picker${panel ? " showing-panel" : ""}`}
      onPointerDownCapture={() => {
        suppressClick.current = false;
      }}
      onClickCapture={(event) => {
        if (suppressClick.current && event.detail !== 0) {
          event.preventDefault();
          event.stopPropagation();
        }
      }}
    >
      <h1 className="sr-only">Slotshot</h1>
      <div className="slot-viewport" ref={viewport}>
        <div
          className={`slots ${layout.scroll ? "scrolling" : ""} ${dragging ? "dragging" : ""} ${pending ? "choosing" : ""}`}
          style={{
            gridTemplateColumns: `repeat(${layout.columns * 2}, ${(layout.width - 8) / 2}px)`,
            gridAutoRows: `${layout.height}px`,
          }}
          ref={grid}
          role="group"
          aria-label={
            pending
              ? "Choose screenshot destination. Occupied slots replace immediately."
              : "Screenshot slots"
          }
          onKeyDown={(event) => {
            if (
              ![
                "ArrowLeft",
                "ArrowRight",
                "ArrowUp",
                "ArrowDown",
                "Home",
                "End",
              ].includes(event.key)
            )
              return;
            const buttons = Array.from(
              grid.current?.querySelectorAll<HTMLButtonElement>(".slot") ?? [],
            );
            const current = buttons.indexOf(
              document.activeElement as HTMLButtonElement,
            );
            if (current < 0) return;
            event.preventDefault();
            const next = nextSlotIndex(
              current,
              event.key,
              layout.columns,
              buttons.length,
            );
            buttons[next]?.focus();
            if (!pending)
              setSelection(
                selectSlot(selection, next + 1, {
                  shift: event.shiftKey,
                  toggle: false,
                }),
              );
          }}
        >
          {view?.slots.map((entry, index) => {
            const id = index + 1;
            const picked = !pending && !!entry && selection.ids.includes(id);
            const description = entry
              ? `${entry.width} × ${entry.height} pixels${failedPreviews.includes(id) ? ", preview unavailable" : ""}`
              : "Empty";
            const label = pending
              ? `${entry ? "Replace" : "Store in"} slot ${id} · ${description} · Press ${id % 10}`
              : `Slot ${id} · ${description}`;
            return (
              <button
                key={id}
                className={`slot ${entry ? "occupied" : "empty"} ${picked ? "selected" : ""}`}
                style={{ gridColumnStart: layout.starts[index] }}
                title={label}
                aria-pressed={pending || !entry ? undefined : picked}
                aria-label={label}
                aria-keyshortcuts={pending ? String(id % 10) : undefined}
                disabled={(busy && !pending) || committing}
                onContextMenu={(e) => e.preventDefault()}
                onDragStart={(e) => e.preventDefault()}
                onPointerDown={(e) => pointerDown(e, id)}
                onPointerMove={pointerMove}
                onLostPointerCapture={(e) => {
                  if (press.current?.pointerId === e.pointerId)
                    press.current = null;
                }}
                onClick={(e) => {
                  if (mac && e.ctrlKey) return;
                  if (pending) {
                    void chooseDestination(id);
                    return;
                  }
                  setSelection(
                    selectSlot(selection, id, {
                      shift: e.shiftKey,
                      toggle: mac ? e.metaKey : e.ctrlKey,
                    }),
                  );
                }}
              >
                <span className="slot-number">{id}</span>
                {entry && (
                  <Thumbnail
                    key={`${entry.token}:${previewVersion}`}
                    id={id}
                    token={entry.token}
                    fit={previewFit(entry, layout)}
                    report={reportPreview}
                  />
                )}
                {pending &&
                  (entry ? (
                    <span className="replace">
                      <Icon name="replace" />
                      Replace
                    </span>
                  ) : (
                    <span className="available">
                      <Icon name="plus" />
                    </span>
                  ))}
                {picked && (
                  <span className="check">
                    <Icon name="check" />
                  </span>
                )}
              </button>
            );
          })}
        </div>
        {!view && (
          <div className="unavailable">
            {warning
              ? "Local slots unavailable. Check Activity for details."
              : "Loading local slots…"}
          </div>
        )}
      </div>
      <footer className="toolbar" ref={toolbar} data-tauri-drag-region>
        {pending ? (
          <>
            <strong>Choose a slot</strong>
            <span className="destination-hint">{keys}</span>
            <div className="space" data-tauri-drag-region />
            {issues.capture && activity}
            <button
              disabled={committing}
              aria-keyshortcuts="Escape"
              onClick={() => void chooseDestination(null)}
            >
              Cancel <kbd>Esc</kbd>
            </button>
          </>
        ) : !view && warning ? (
          <>
            {activity}
            <div className="space" data-tauri-drag-region />
            <button className="primary" disabled={busy} onClick={reload}>
              Reload
            </button>
          </>
        ) : selected ? (
          <>
            <strong>{occupied.length} selected</strong>
            {!warning && !saved && (
              <span className="hint">
                {mac ? "⌘-click" : "Ctrl + click"} to add or remove
              </span>
            )}
            <div className="space" data-tauri-drag-region />
            {activity}
            <button
              className="primary"
              disabled={!ready || setup}
              onClick={save}
            >
              <Icon name="save" />
              Save
            </button>
            <button disabled={!ready} onClick={clear}>
              <Icon name="clear" />
              Clear
            </button>
            <span className="divider" />
            <button disabled={busy} onClick={deselect}>
              Deselect
            </button>
          </>
        ) : (
          <>
            <button
              className="primary"
              disabled={!ready || setup}
              title="Capture a region, then choose a slot"
              onClick={(event) => capture("store", event.currentTarget)}
            >
              <Icon name="capture" />
              Capture to slot
            </button>
            <button
              disabled={!ready || setup}
              title="Save a new region directly to the export folder"
              onClick={(event) => capture("save", event.currentTarget)}
            >
              <Icon name="save" />
              Capture to file
            </button>
            <div className="space" data-tauri-drag-region />
            {!hasDropped && !warning && (
              <span className="hint">
                <Icon name="hand" />
                Drag out · Click to select
              </span>
            )}
            {activity}
            <button
              className="icon-button"
              aria-label="Settings"
              title="Settings"
              aria-haspopup="dialog"
              disabled={!ready}
              onClick={(event) => {
                restoreFocus.current = event.currentTarget;
                openSettings();
              }}
            >
              <Icon name="settings" />
            </button>
          </>
        )}
        <span className="sr-only" role="status" aria-atomic="true">
          {pending
            ? `Choose a slot. ${keys}. Occupied slots replace immediately. Escape cancels.`
            : busy
              ? "Working…"
              : `${selected ? occupied.length + " selected. " : ""}${message}`}
        </span>
        {warning && (
          <span className="sr-only" role="alert">
            {warning}
          </span>
        )}
      </footer>

      {details ? (
        <Sheet label="Activity" close={() => setDetails(false)}>
          {warning && <p className="warning activity-message">{warning}</p>}
          {issues.export && (
            <p>
              After fixing the problem, select only the failed slots and try
              Save again.
            </p>
          )}
          {message && <p className="activity-message">{message}</p>}
          {warning && native && !pending && (
            <div className="dialog-actions">
              {view && !setup && (
                <button
                  className="secondary"
                  disabled={busy}
                  onClick={openSettings}
                >
                  Settings
                </button>
              )}
              <button className="primary" disabled={busy} onClick={reload}>
                Reload
              </button>
            </div>
          )}
        </Sheet>
      ) : (
        (settings || setup) &&
        view && (
          <Sheet
            label={setup ? "Choose where exports go" : "Settings"}
            close={setup ? undefined : () => setSettings(false)}
          >
            <Settings
              directory={view.exportDirectory}
              pictures={view.defaultDirectory}
              count={count}
              ready={ready}
              mac={mac}
              error={
                issues.folder || issues.storage || view.warning || undefined
              }
              configure={(useDefault) =>
                void change(
                  () => invoke<boolean>("configure_exports", { useDefault }),
                  useDefault
                    ? "Export folder set to Pictures."
                    : "Export folder updated.",
                  "folder",
                )
              }
              resize={changeCount}
            />
          </Sheet>
        )
      )}
      {confirmation && (
        <Sheet
          label={confirmation.title}
          confirm
          close={() => setConfirmation(null)}
        >
          <p>
            This permanently deletes{" "}
            {confirmation.screenshots === 1
              ? "the screenshot and its thumbnail"
              : "the screenshots and their thumbnails"}
            . Exported files are kept.
          </p>
          <div className="dialog-actions">
            <button className="secondary" onClick={() => setConfirmation(null)}>
              Cancel
            </button>
            <button
              className="danger"
              onClick={() => {
                setConfirmation(null);
                confirmation.action();
              }}
            >
              {confirmation.button}
            </button>
          </div>
        </Sheet>
      )}
    </main>
  );
}
