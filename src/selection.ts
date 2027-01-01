export type SelectionState = { ids: number[]; anchor: number | null };
export type Modifiers = { shift: boolean; toggle: boolean };
export type SlotPress = { id: number; pointerId: number; x: number; y: number };

// Keep the click (including its modifiers) undecided until the pointer is up.
export function crossedDragThreshold(
  press: SlotPress,
  event: {
    pointerId: number;
    clientX: number;
    clientY: number;
    buttons: number;
  },
) {
  return (
    event.pointerId === press.pointerId &&
    (event.buttons & 1) !== 0 &&
    Math.hypot(event.clientX - press.x, event.clientY - press.y) >= 7
  );
}

export function selectSlot(
  current: SelectionState,
  id: number,
  modifiers: Modifiers,
  preserveGroup = false,
): SelectionState {
  if (modifiers.shift && current.anchor !== null) {
    const start = Math.min(current.anchor, id);
    const end = Math.max(current.anchor, id);
    return {
      anchor: current.anchor,
      ids: Array.from({ length: end - start + 1 }, (_, i) => start + i),
    };
  }
  if (modifiers.toggle) {
    return {
      anchor: id,
      ids: current.ids.includes(id)
        ? current.ids.filter((item) => item !== id)
        : [...current.ids, id].sort((a, b) => a - b),
    };
  }
  if (preserveGroup && current.ids.includes(id)) return current;
  return { anchor: id, ids: [id] };
}

/** Destination shortcuts are active only while a pending capture owns the picker. */
export function destinationSlot(key: string, count: number): number | null {
  if (!/^[0-9]$/.test(key)) return null;
  const id = key === "0" ? 10 : Number(key);
  return id <= count ? id : null;
}

export function destinationHint(count: number) {
  if (count === 1) return "Press 1";
  return count === 10 ? "Press 1–9 · 0 for 10" : `Press 1–${count}`;
}
