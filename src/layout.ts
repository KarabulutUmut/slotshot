const gap = 8;
const ratio = 108 / 90;
const minimum = 72;

// Fill ordinary frames, but keep the whole crop visible when covering would
// discard over half of a very wide or tall screenshot.
export function previewFit(
  image: { width: number; height: number },
  frame: { width: number; height: number },
) {
  const scale = (image.width * frame.height) / (image.height * frame.width);
  return scale < 0.5 || scale > 2 ? "contain" : "cover";
}

// Keep a single list of mounted previews, even when a resize moves them between
// rows. Each row is centered and differs from the next by at most one slot.
export function slotRows(count: number, columns: number) {
  const rows = Math.ceil(count / columns);
  return Array.from(
    { length: rows },
    (_, row) => Math.floor(count / rows) + Number(row < count % rows),
  );
}

export function fitSlots(count: number, width: number, height: number) {
  const available = (space: number, items: number) =>
    (space + gap) / items - gap;
  let columns = 1;
  let largest = 0;
  for (let rows = 1; rows <= count; rows++) {
    const across = Math.ceil(count / rows);
    const size = Math.min(
      available(width, across),
      available(height, rows) * ratio,
      220,
    );
    if (size > largest) {
      largest = size;
      columns = across;
    }
  }
  // Prefer a second, scrollable row to illegible badges and Replace labels.
  if (largest < minimum) {
    const capacity = Math.max(1, Math.floor((width + gap) / (minimum + gap)));
    columns = Math.ceil(count / Math.ceil(count / capacity));
    largest = Math.min(
      108,
      available(width, columns),
      Math.max(minimum, height * ratio),
    );
  }
  const tile = Math.max(1, Math.floor(largest));
  const rows = slotRows(count, columns);
  const tileHeight = tile / ratio;
  const tileWidth =
    count <= 2
      ? Math.min(220, Math.floor(available(width, columns)), tile * 2)
      : tile;
  // Half tracks center short rows without inserting empty grid cells.
  const starts = rows.flatMap((length) =>
    Array.from({ length }, (_, i) => columns - length + 1 + i * 2),
  );
  return {
    columns,
    starts,
    width: tileWidth,
    height: tileHeight,
    scroll: tileHeight * rows.length + gap * (rows.length - 1) > height,
  };
}

export function nextSlotIndex(
  current: number,
  key: string,
  columns: number,
  count: number,
) {
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  if (key === "ArrowLeft") return Math.max(0, current - 1);
  if (key === "ArrowRight") return Math.min(count - 1, current + 1);
  const rows = slotRows(count, columns);
  let start = 0;
  for (const [row, length] of rows.entries()) {
    if (current < start + length) {
      if (key === "ArrowUp") return row ? current - rows[row - 1] : 0;
      const next = rows[row + 1];
      return next
        ? Math.min(current + length, start + length + next - 1)
        : count - 1;
    }
    start += length;
  }
  return current;
}
