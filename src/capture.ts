import { invoke } from "@tauri-apps/api/core";
export type Destination = "store" | "save";
export type Selection = { x1: number; y1: number; x2: number; y2: number };
export type Outcome =
  | { status: "cancelled" }
  | { status: "choosing"; capture: number; width: number; height: number }
  | { status: "stored"; slot: number; width: number; height: number }
  | { status: "saved"; path: string; width: number; height: number };
export type DesktopView = {
  sequence: number;
  busy: boolean;
  outcome: Outcome | null;
  message: string | null;
  error: boolean;
  settings: boolean;
};

// Both the desktop event and the button reply carry the same Rust snapshot.
export function desktopUpdate(previous: number, next: DesktopView) {
  if (next.sequence <= previous) return null;
  const { outcome } = next;
  let message = next.message;
  let selection = null;
  if (outcome?.status === "stored") {
    selection = { ids: [outcome.slot], anchor: outcome.slot };
    message = `Stored ${outcome.width} × ${outcome.height} PNG in slot ${outcome.slot}.`;
  } else if (outcome?.status === "saved") {
    message = `Saved ${outcome.width} × ${outcome.height} PNG to ${outcome.path}`;
  } else if (outcome?.status === "cancelled") {
    message = "Capture cancelled.";
  }
  return {
    sequence: next.sequence,
    busy: next.busy,
    settings: next.settings,
    error: next.error,
    message,
    selection,
    pending: outcome?.status === "choosing" ? outcome : null,
    // A storage error can follow a committed assignment.
    refresh: next.error || outcome?.status === "stored",
  };
}

export const captureRegion = (destination: Destination) =>
  invoke<DesktopView>("capture_region", { destination });
export const regionReady = () => invoke<void>("region_ready");
export const regionInteractive = (capture: number) =>
  invoke<void>("region_interactive", { capture });
export const finishRegion = (capture: number, selection: Selection) =>
  invoke<void>("finish_region", { capture, selection });
export const cancelRegion = (capture: number, failed = false) =>
  invoke<void>("cancel_region", { capture, failed });
export const chooseCaptureSlot = (capture: number, slot: number | null) =>
  invoke<void>("choose_capture_slot", { capture, slot });
