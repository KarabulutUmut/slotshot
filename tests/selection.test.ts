import assert from "node:assert/strict";
import test from "node:test";
import {
  crossedDragThreshold,
  destinationHint,
  selectSlot,
  destinationSlot,
} from "../src/selection.ts";

const plain = { shift: false, toggle: false };
const toggle = { shift: false, toggle: true };
const shift = { shift: true, toggle: false };

test("only the pressed pointer can cross the seven-pixel drag threshold", () => {
  const start = { id: 2, pointerId: 7, x: 100, y: 80 };
  const move = { pointerId: 7, buttons: 1, clientX: 93, clientY: 80 };
  assert.equal(crossedDragThreshold(start, move), true);
  assert.equal(crossedDragThreshold(start, { ...move, clientX: 94 }), false);
  assert.equal(
    crossedDragThreshold(start, { ...move, clientX: 105, clientY: 85 }),
    true,
  );
  assert.equal(crossedDragThreshold(start, { ...move, pointerId: 8 }), false);
  assert.equal(crossedDragThreshold(start, { ...move, buttons: 0 }), false);
});

test("plain selection, individual toggles, and reverse ranges", () => {
  const first = selectSlot({ ids: [], anchor: null }, 5, plain);
  assert.deepEqual(selectSlot(first, 2, shift), {
    ids: [2, 3, 4, 5],
    anchor: 5,
  });
  const added = selectSlot(first, 2, toggle);
  assert.deepEqual(added, { ids: [2, 5], anchor: 2 });
  assert.deepEqual(selectSlot(added, 5, toggle).ids, [2]);
  assert.deepEqual(selectSlot(added, 3, plain).ids, [3]);
});

test("dragging a selected thumbnail preserves the group; an unselected one replaces it", () => {
  const group = { ids: [1, 3, 4], anchor: 1 };
  assert.deepEqual(selectSlot(group, 3, plain, true), group);
  assert.deepEqual(selectSlot(group, 2, plain, true).ids, [2]);
  assert.deepEqual(selectSlot(group, 1, plain).ids, [1]);
});

test("range without an anchor selects one slot; ranges include empty positions", () => {
  assert.deepEqual(selectSlot({ ids: [], anchor: null }, 3, shift).ids, [3]);
  assert.deepEqual(
    selectSlot({ ids: [1], anchor: 1 }, 4, shift).ids,
    [1, 2, 3, 4],
  );
});

test("destination keys respect configured count and 0 selects slot 10", () => {
  assert.equal(destinationHint(1), "Press 1");
  assert.equal(destinationHint(5), "Press 1–5");
  assert.equal(destinationHint(9), "Press 1–9");
  assert.equal(destinationHint(10), "Press 1–9 · 0 for 10");
  for (let count = 1; count <= 10; count++) {
    for (let id = 1; id <= 10; id++) {
      assert.equal(
        destinationSlot(id === 10 ? "0" : String(id), count),
        id <= count ? id : null,
      );
    }
  }
  for (const key of ["Enter", "Escape", "10", "a", "", "ArrowRight"]) {
    assert.equal(destinationSlot(key, 10), null);
  }
});
