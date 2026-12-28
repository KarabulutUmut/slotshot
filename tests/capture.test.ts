import assert from "node:assert/strict";
import test from "node:test";
import { desktopUpdate, type DesktopView } from "../src/capture.ts";

const stored: DesktopView = {
  sequence: 3,
  busy: false,
  outcome: { status: "stored", slot: 4, width: 640, height: 480 },
  message: null,
  error: false,
  settings: false,
};

test("the first Store delivery selects and refreshes once, even across a later capture", () => {
  const first = desktopUpdate(0, stored)!;
  assert.deepEqual(first.selection, { ids: [4], anchor: 4 });
  assert.equal(first.message, "Stored 640 × 480 PNG in slot 4.");
  assert.equal(first.refresh, true);
  assert.equal(desktopUpdate(first.sequence, { ...stored }), null);

  const choosing = desktopUpdate(first.sequence, {
    ...stored,
    sequence: 4,
    busy: true,
    outcome: { status: "choosing", capture: 9, width: 640, height: 480 },
  })!;
  assert.equal(choosing.pending?.capture, 9);
  assert.equal(choosing.busy, true);
  assert.equal(choosing.refresh, false);
  assert.equal(desktopUpdate(choosing.sequence, stored), null);
  // Same slot and dimensions still constitute a new assignment.
  const second = desktopUpdate(choosing.sequence, { ...stored, sequence: 5 })!;
  assert.equal(second.pending, null);
  assert.equal(second.busy, false);
  assert.equal(second.refresh, true);
  assert.equal(desktopUpdate(second.sequence, stored), null);
});

test("native-only cancellation and Save preserve selection and require no slot reads", () => {
  const cancelled = desktopUpdate(2, {
    ...stored,
    outcome: { status: "cancelled" },
  })!;
  assert.equal(cancelled.message, "Capture cancelled.");
  assert.equal(cancelled.refresh, false);
  assert.equal(cancelled.selection, null);
  assert.equal(cancelled.pending, null);
  assert.equal(cancelled.busy, false);
  const saved = desktopUpdate(cancelled.sequence, {
    ...stored,
    sequence: 5,
    outcome: { status: "saved", width: 64, height: 32, path: "test.png" },
  })!;
  assert.equal(saved.message, "Saved 64 × 32 PNG to test.png");
  assert.equal(saved.selection, null);
  assert.equal(saved.refresh, false);
  assert.equal(saved.busy, false);
});

test("capture errors reconcile once and cannot overwrite a successful retry", () => {
  const error = {
    ...stored,
    outcome: null,
    message: "Changes committed, but obsolete files could not be deleted.",
    error: true,
  };
  const failed = desktopUpdate(2, error)!;
  assert.equal(failed.message, error.message);
  assert.equal(failed.error, true);
  assert.equal(failed.busy, false);
  assert.equal(failed.refresh, true);
  assert.equal(desktopUpdate(failed.sequence, error), null);
  const retry = desktopUpdate(failed.sequence, { ...stored, sequence: 6 })!;
  assert.equal(retry.error, false);
  assert.equal(retry.selection?.anchor, 4);
  assert.equal(desktopUpdate(retry.sequence, error), null);
});
