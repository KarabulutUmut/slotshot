import assert from "node:assert/strict";
import test from "node:test";
import { reportActivity, type Activity } from "../src/activity.ts";

test("reloading a preview or cancelling a capture keeps failed exports accessible until retry", () => {
  const empty: Activity = { message: "", issues: {} };
  const failed = reportActivity(empty, "export", "Saved 1 of 3 PNGs.", true);
  const more = reportActivity(failed, "storage", "Missing manifest.", true);
  const reloaded = reportActivity(more, "storage", "Slots reloaded.", false);
  const cancelled = reportActivity(
    reloaded,
    "capture",
    "Capture cancelled.",
    false,
  );
  assert.deepEqual(cancelled.issues, { export: "Saved 1 of 3 PNGs." });
  const retried = reportActivity(cancelled, "export", "Saved 2 PNGs.", false);
  assert.deepEqual(retried, { message: "Saved 2 PNGs.", issues: {} });
  assert.equal(more.issues.storage, "Missing manifest.");
});
