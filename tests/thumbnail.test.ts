import assert from "node:assert/strict";
import { resolveObjectURL } from "node:buffer";
import test from "node:test";
import { setImmediate } from "node:timers/promises";
import { loadThumbnail } from "../src/thumbnail.ts";

const bytes = (value: number) => Uint8Array.of(value).buffer;

test("replacing or clearing one preview only revokes its own URL", async () => {
  const urls: string[] = [];
  const show = (value: number) =>
    loadThumbnail(
      Promise.resolve(bytes(value)),
      (url) => urls.push(url),
      () => assert.fail("unexpected preview failure"),
    );
  const first = show(1);
  const second = show(2);
  await setImmediate();
  first();
  const replacement = show(3);
  await setImmediate();
  assert.equal(urls.length, 3);
  assert.equal(resolveObjectURL(urls[0]), undefined);
  assert.equal(resolveObjectURL(urls[1])?.type, "image/png");
  assert.deepEqual(await resolveObjectURL(urls[2])?.arrayBuffer(), bytes(3));
  replacement();
  assert.equal(resolveObjectURL(urls[2]), undefined);
  assert.ok(resolveObjectURL(urls[1]));
  second();
  assert.equal(resolveObjectURL(urls[1]), undefined);
});

test("late bytes and errors from superseded requests cannot replace a newer preview", async (t) => {
  const create = t.mock.method(URL, "createObjectURL");
  let resolveOld!: (bytes: ArrayBuffer) => void;
  let rejectMiddle!: (error: Error) => void;
  const shown: string[] = [];
  const failures: boolean[] = [];
  const start = (request: Promise<ArrayBuffer>) =>
    loadThumbnail(
      request,
      (url) => shown.push(url),
      (failed) => failures.push(failed),
    );
  const removeOld = start(
    new Promise((resolve) => {
      resolveOld = resolve;
    }),
  );
  removeOld();
  const removeMiddle = start(
    new Promise((_, reject) => {
      rejectMiddle = reject;
    }),
  );
  removeMiddle();
  const removeCurrent = start(Promise.resolve(bytes(3)));
  await setImmediate();
  rejectMiddle(new Error("obsolete"));
  resolveOld(bytes(1));
  await setImmediate();
  assert.deepEqual(failures, []);
  assert.equal(shown.length, 1);
  assert.equal(create.mock.callCount(), 1);
  assert.deepEqual(await resolveObjectURL(shown[0])?.arrayBuffer(), bytes(3));
  removeCurrent();
  assert.equal(resolveObjectURL(shown[0]), undefined);
});

test("a failed preview clears its warning on retry and releases the repaired URL", async () => {
  const failures: boolean[] = [];
  const report = (failed: boolean) => failures.push(failed);
  const remove = loadThumbnail(Promise.reject("damaged"), assert.fail, report);
  await setImmediate();
  assert.deepEqual(failures, [true]);
  remove();
  const shown: string[] = [];
  const retry = loadThumbnail(
    Promise.resolve(bytes(1)),
    (url) => shown.push(url),
    report,
  );
  await setImmediate();
  assert.deepEqual(failures, [true, false]);
  assert.ok(resolveObjectURL(shown[0]));
  retry();
  assert.equal(resolveObjectURL(shown[0]), undefined);
});
