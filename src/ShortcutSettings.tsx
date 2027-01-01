import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useActionFocus } from "./useActionFocus";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import {
  defaultShortcuts,
  displayShortcut,
  recordedShortcut,
  type ShortcutConfig,
  type ShortcutView,
} from "./shortcuts";

const labels = ["Capture to slot", "Capture to file", "Show or hide picker"];

export default function ShortcutSettings({
  mac,
  disabled,
}: {
  mac: boolean;
  disabled: boolean;
}) {
  const [view, setView] = useState<ShortcutView | null>(null);
  const [recording, setRecording] = useState<number | null>(null);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const rememberAction = useActionFocus(saving);
  const recorder = useRef<number | null>(null);
  const working = useRef(false);
  const previous = useRef(defaultShortcuts().keys);
  const feedback = useRef<HTMLParagraphElement>(null);

  const stop = useCallback(() => {
    if (recorder.current === null) return;
    recorder.current = null;
    setRecording(null);
    void invoke("shortcut_recording", { recording: false }).catch(() => {});
  }, []);

  const save = useCallback(
    async (config: ShortcutConfig) => {
      if (working.current) return;
      working.current = true;
      rememberAction();
      setSaving(true);
      setError("");
      stop();
      try {
        setView(await invoke<ShortcutView>("configure_shortcuts", { config }));
      } catch (e) {
        setError(String(e));
        // A conflict leaves the previous assignment; report any rollback failure too.
        try {
          setView(await invoke<ShortcutView>("shortcut_view"));
        } catch (reloadError) {
          setError(`${String(e)} ${String(reloadError)}`);
        }
      } finally {
        working.current = false;
        setSaving(false);
      }
    },
    [stop, rememberAction],
  );
  const assign = useCallback(
    (index: number, key: string | null) => {
      if (!view) return;
      const keys = [...view.config.keys];
      if (!key) previous.current[index] = keys[index];
      keys[index] = key;
      void save({ ...view.config, keys });
    },
    [view, save],
  );
  useEffect(() => {
    void invoke<ShortcutView>("shortcut_view")
      .then(setView)
      .catch((e: unknown) => setError(String(e)));
    window.addEventListener("blur", stop);
    return () => {
      window.removeEventListener("blur", stop);
      stop();
    };
  }, [stop]);
  useEffect(() => {
    const unlisten = listen<string>("shortcut-recorded", ({ payload }) => {
      if (recorder.current !== null) assign(recorder.current, payload);
    });
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, [assign]);
  useLayoutEffect(() => {
    feedback.current?.scrollIntoView({ block: "nearest" });
    if (recording === null) return;
    const record = (event: KeyboardEvent) => {
      if (event.key === "Tab") {
        stop();
        return;
      }
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.key === "Escape") {
        stop();
        return;
      }
      const key = recordedShortcut(event);
      if (key && recorder.current === recording) assign(recording, key);
    };
    window.addEventListener("keydown", record, true);
    return () => window.removeEventListener("keydown", record, true);
  }, [recording, assign, stop, error]);

  const record = (index: number) => {
    if (recorder.current === index) {
      stop();
      return;
    }
    setError("");
    recorder.current = index;
    setRecording(index);
    void invoke("shortcut_recording", { recording: true }).catch(
      (e: unknown) => {
        if (recorder.current !== index) return;
        stop();
        setError(String(e));
      },
    );
  };
  const locked = !view || saving || disabled;
  return (
    <section className="shortcut-settings" aria-label="Global shortcuts">
      <div className="section-title">
        <h3>Shortcuts</h3>
        <button
          className="link"
          aria-label="Reset shortcuts"
          disabled={locked}
          onClick={() => void save(defaultShortcuts())}
        >
          Reset
        </button>
      </div>
      <div className="preference-group">
        {labels.map((label, index) => {
          const key = view?.config.keys[index] ?? null;
          const shown = view
            ? displayShortcut(key, mac).replace(/\+/g, " + ")
            : "Loading…";
          const active = recording === index;
          return (
            <div key={label} className="preference shortcut-row">
              <span>{label}</span>
              <button
                className={mac ? "keycap symbols" : "keycap"}
                disabled={locked}
                aria-label={`${label} shortcut, ${active ? "cancel recording" : shown}`}
                title={active ? "Cancel recording" : "Record shortcut"}
                aria-pressed={active}
                aria-describedby={active ? "recording-help" : undefined}
                onClick={(event) => {
                  event.currentTarget.focus();
                  record(index);
                }}
                onBlur={() => {
                  if (recorder.current === index) stop();
                }}
              >
                {active ? "Press keys…" : shown}
              </button>
              <button
                className="switch"
                role="switch"
                aria-checked={!!key}
                aria-label={`${label} shortcut`}
                title={key ? "Disable shortcut" : "Enable shortcut"}
                disabled={locked}
                onClick={() =>
                  assign(index, key ? null : previous.current[index])
                }
              />
              {view?.errors[index] && (
                <p className="warning" role="alert">
                  {view.errors[index]}
                </p>
              )}
              {active && (
                <p ref={feedback} id="recording-help" role="status">
                  Use two or more modifiers including{" "}
                  {mac ? "Control or Command" : "Ctrl"}, then a letter, number
                  or function key. Esc cancels.
                  {mac &&
                    " macOS can share shortcuts. Choose an unused combination."}
                </p>
              )}
            </div>
          );
        })}
      </div>
      {error && (
        <p ref={feedback} className="warning" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
