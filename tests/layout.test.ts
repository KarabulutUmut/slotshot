import assert from "node:assert/strict";
import test from "node:test";
import {
  fitSlots,
  nextSlotIndex,
  previewFit,
  slotRows,
} from "../src/layout.ts";

test("panoramas and tall strips keep their whole image without stretching ordinary previews", () => {
  const tile = fitSlots(5, 572, 90);
  assert.equal(previewFit({ width: 1920, height: 1080 }, tile), "cover");
  assert.equal(previewFit({ width: 1200, height: 100 }, tile), "contain");
  assert.equal(previewFit({ width: 100, height: 1200 }, tile), "contain");
  const wide = fitSlots(1, 340, 90);
  assert.equal(previewFit({ width: 500, height: 800 }, wide), "contain");
  assert.equal(previewFit({ width: 1920, height: 1080 }, wide), "cover");
});

for (const count of [1, 5, 10]) {
  for (const [width, height] of [
    [616, 148],
    [356, 96],
    [856, 296],
    [1216, 96],
    [356, 596],
  ]) {
    test(`${count} slots fit or remain scrollable in ${width} × ${height}`, () => {
      const layout = fitSlots(count, width, height);
      const rows = Math.ceil(count / layout.columns);
      assert.ok(
        layout.width * layout.columns + 8 * (layout.columns - 1) <= width,
      );
      assert.ok(layout.width >= 72 && layout.width <= 220);
      if (count === 1) assert.ok(layout.width / layout.height <= 2.4);
      else assert.ok(Math.abs(layout.width / layout.height - 1.2) < 0.001);
      if (!layout.scroll)
        assert.ok(layout.height * rows + 8 * (rows - 1) <= height);
    });
  }
}
test("height changes size and wrapping, width can put ten slots in one row", () => {
  const short = fitSlots(10, 616, 148);
  const tall = fitSlots(10, 616, 600);
  assert.ok(tall.width > short.width);
  assert.ok(tall.columns < short.columns);
  assert.equal(fitSlots(10, 1216, 148).columns, 10);
  assert.equal(fitSlots(10, 616, 300).columns, 5);
  assert.equal(fitSlots(10, 616, 148).columns, 5);
  assert.equal(fitSlots(10, 616, 148).scroll, false);
});
test("extreme short heights scroll the grid instead of squeezing out the toolbar", () => {
  assert.equal(fitSlots(10, 350, 50).scroll, true);
});

test("keyboard navigation follows responsive columns and clamps incomplete rows", () => {
  assert.equal(nextSlotIndex(1, "ArrowDown", 5, 10), 6);
  assert.equal(nextSlotIndex(1, "ArrowDown", 3, 10), 4);
  // Four balanced rows of 3, 3, 2 and 2.
  assert.equal(nextSlotIndex(9, "ArrowUp", 3, 10), 7);
  assert.equal(nextSlotIndex(5, "ArrowDown", 3, 10), 7);
  assert.equal(nextSlotIndex(8, "ArrowDown", 3, 10), 9);
  assert.equal(nextSlotIndex(0, "ArrowLeft", 3, 10), 0);
  assert.equal(nextSlotIndex(9, "ArrowRight", 3, 10), 9);
  assert.equal(nextSlotIndex(5, "Home", 3, 10), 0);
  assert.equal(nextSlotIndex(2, "End", 3, 10), 9);
});

test("the default shelf keeps 108 × 90 previews in one or two rows", () => {
  for (const [count, width, height, columns] of [
    [3, 340, 90, 3],
    [4, 456, 90, 4],
    [5, 572, 90, 5],
    [6, 340, 188, 3],
    [7, 456, 188, 4],
    [10, 572, 188, 5],
  ]) {
    const layout = fitSlots(count, width, height);
    assert.deepEqual(
      [layout.columns, layout.width, layout.height, layout.scroll],
      [columns, 108, 90, false],
    );
  }
  assert.deepEqual(fitSlots(7, 456, 188).starts, [1, 3, 5, 7, 2, 4, 6]);
});

test("every count remains centered, balanced and reachable across small and large sizes", () => {
  for (let count = 1; count <= 10; count++) {
    for (const width of [240, 300, 340, 460, 572, 960, 1260]) {
      for (const height of [48, 72, 90, 188, 420, 664]) {
        const layout = fitSlots(count, width, height);
        assert.equal(layout.starts.length, count);
        assert.ok(
          layout.width * layout.columns + 8 * (layout.columns - 1) <= width,
        );
        const rows = slotRows(count, layout.columns);
        assert.ok(Math.max(...rows) - Math.min(...rows) <= 1);
        let start = 0;
        for (const length of rows) {
          const positions = layout.starts.slice(start, start + length);
          assert.equal(
            positions[0] + positions[length - 1],
            2 * layout.columns,
          );
          for (let i = 1; i < length; i++)
            assert.equal(positions[i] - positions[i - 1], 2);
          start += length;
        }
        assert.equal(start, count);
      }
    }
  }
});
