import assert from "node:assert/strict";
import test from "node:test";
import { exportFeedback } from "../src/exports.ts";

const missing = "Slot 2: Restore the original PNG and choose Reload.";
const offline =
  "Slot 3: Reconnect the drive or choose another folder in Settings.";

test("Save reports the number of completed exports and their paths", () => {
  assert.deepEqual(exportFeedback({ saved: ["one.png"], failed: [] }), {
    failure: false,
    message: "Saved 1 PNG.\none.png",
  });
  assert.deepEqual(
    exportFeedback({ saved: ["one.png", "two.png"], failed: [] }),
    {
      failure: false,
      message: "Saved 2 PNGs.\none.png\ntwo.png",
    },
  );
});

test("partial success needs attention and puts the reason before saved paths", () => {
  assert.deepEqual(
    exportFeedback({ saved: ["one.png", "three.png"], failed: [missing] }),
    {
      failure: true,
      message: `Saved 2 of 3 PNGs.\n${missing}\none.png\nthree.png`,
    },
  );
});

test("total failure needs attention and reports every failed slot", () => {
  assert.deepEqual(exportFeedback({ saved: [], failed: [missing, offline] }), {
    failure: true,
    message: `Saved 0 of 2 PNGs.\n${missing}\n${offline}`,
  });
});

test("failed batches include the attempted count and an empty result never claims success", () => {
  assert.deepEqual(exportFeedback({ saved: [], failed: [offline] }), {
    failure: true,
    message: `Saved 0 of 1 PNG.\n${offline}`,
  });
  assert.deepEqual(exportFeedback({ saved: [], failed: [] }), {
    failure: true,
    message: "No PNGs saved.",
  });
});
