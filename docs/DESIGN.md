# Shelf design

Stage 4 replaces the earlier Template 1 layout. The [product rules](PRODUCT.md)
still govern capture, storage, exports and native file transfer. The
[previous showcase](design/Slotshot%20Mac%20Utility%20Showcase.png) remains
in the repository for historical context.

## Size and appearance

The five-slot Shelf uses **592 × 146 logical pixels of content** plus native
chrome. A 10 px top and side inset surrounds five 108 × 90 previews with 8 px
gaps. Leave 9 px before the 29 px action row and 8 px below it. The surface
has a 22 px corner radius and each preview has a 14 px radius.

| Slots | Default content size | Rows |
| ----- | -------------------- | ---- |
| 1–3   | 360 × 146            | 1    |
| 4     | 476 × 146            | 1    |
| 5     | 592 × 146            | 1    |
| 6     | 360 × 244            | 2    |
| 7–8   | 476 × 244            | 2    |
| 9–10  | 592 × 244            | 2    |

Follow the system theme. Dark uses smoke blue with a pale blue primary
action. Light uses a cool near-white surface with a deep blue primary action.
Use the system font, small line icons and subtle borders. Native glass or HUD
vibrancy on macOS and Acrylic on Windows depend on OS support. CSS supplies
contrast and an opaque fallback. Changes to color, shadow and switch position
take 120 ms when motion is allowed. Input, focus and capture never wait for them.

Native controls handle movement, resizing and close. Close hides the picker.
Quit exits Slotshot. The native close button is the only close affordance.
The macOS traffic lights sit above the previews. Empty space in the toolbar
and panel heading also supports window dragging.

The normal resize range is 320 × 128 through 1280 × 720, limited by the work
area. Restore adjusts for scale and missing displays. Only the exact former
factory size of 660 × 252 migrates to the new default. Changing the count
adjusts a default-sized Shelf and preserves custom sizes. Normal close, hide
and quit remember position and size. Temporary panels, minimized, maximized
and fullscreen states do not replace the saved picker geometry.

A ResizeObserver measures the available space. Balance and center rows without
changing slot order. Fewer slots can use wider frames. At small sizes, keep the
toolbar visible, hide optional hints first and allow vertical scrolling in
the grid. Use a proportional crop to fill ordinary frames. Show the entire
image if filling would hide over half of it. Hover and accessible labels give
original dimensions. Previews never change the exported or dragged pixels.

## One toolbar

- **Browse.** Keep both capture actions visible alongside Settings. Show
  numbered badges on images and quiet centered numbers in empty slots.
  When space allows, show “Drag out · Click to select” until the first
  successful native drop of the session. A click, cancellation or rejection
  keeps the hint available.
- **Choose a slot.** After region selection for Capture to slot, focus the
  first destination and leave previews in place. Empty slots show a plus
  and occupied slots show **Replace**. Click, use the displayed number keys
  (0 selects slot 10), or move with arrows and press Enter/Space. Replacement
  is immediate. Cancel or Escape discards the pending capture. Keep ordinary
  selection, dragging and unrelated actions out of this mode.
- **Selection.** Show an outline and checkmark, the occupied selection count,
  **Save**, **Clear** and **Deselect**. Click selects one. Shift extends a range.
  Cmd-click on macOS or Ctrl-click on Windows toggles individuals. Escape
  deselects. Confirm Clear before deleting any internal files.
- **Drag.** Start directly on an occupied image. A selected image carries the
  whole occupied group. An unselected image carries just that PNG. Preserve
  source files, ignore the following pointer click and keep results in Activity.
  Receiving apps determine which files they accept.
- **Feedback.** Use a compact Activity control for results and warnings.
  Keep unresolved errors accessible through unrelated actions. Report saved
  and attempted counts on partial or failed exports. A failed preview leaves
  healthy slots usable. Offer Reload for recovery.

## Settings and keyboard access

First use offers Pictures or a native folder chooser. Settings requests
420 × 343 logical pixels and scrolls when necessary. The folder name expands
to show the full path. The stepper changes the count from 1 to 10 and asks
before removing an occupied slot. Exports remain separate PNGs.

Each shortcut has a keycap and an enabled switch. Show recording guidance only
while listening. Reset restores all three defaults. Keep registration errors
readable. Done returns to the picker. Tab moves between controls. Arrow keys
and Home/End reach slots, including those outside the visible rows. Use visible
focus and let Escape handle the innermost interaction first. Dialogs and
shortcut editing exclude numeric destination commands.

See [native acceptance after Stage 4](../README.md#native-acceptance-after-stage-4)
for checks that require a real desktop.

## Earlier validation of Template 1

The following observations apply to earlier builds.

Task 003B.2 native validation used only `~/Applications/Slotshot.app`, rebuilt via
`npm run app:test:mac` with Apple Development signing and strict bundle verification.
Temporary in-memory synthetic previews exercised 1/5/10 slots, empty/occupied/mixed
content, selection, default/minimum/enlarged/wide-short/narrow-tall windows, and
keyboard access to scrolled slots. They were removed before the final build; no
fixture mode ships. The final app restored a 900 × 400 resize after Cmd+Q/reopen,
opened the real capture overlay without reauthorization, and recovered after Escape.
Occupied-count reduction was cancelled safely. All existing slot PNGs, thumbnails,
and manifest remained byte-for-byte unchanged. Automated native pointer drags did
not establish file-drag initiation/transfer; repeat the existing manual receiving-app
checks. Windows GUI, display hot-plug/mixed-DPI restore, and reduced-transparency
appearance remain unverified. Native materials/chrome differ from the reference;
small windows intentionally scroll only the grid, and few slots stay centered.

The Task 003B.3 development material selector, synthetic thumbnail previews, and
associated native commands/permissions were removed in Task 003B.4. The picker
always loads real screenshot thumbnails. There is no material preference or test
mode to persist, and no migration or deletion of existing screenshot data.

Final Task 003B.4 native checks on macOS 26.6.2 confirmed the real-thumbnail picker,
normal Settings sheet, native zoom/restore and geometry retention, a real capture
stored in empty slot 4 and restored after restart, and readable Regular glass with
Reduce Transparency on (restored off afterward). The user confirmed enabled and
disabled labels over light and dark desktop backgrounds. Windows/older-macOS runtime
and receiving-app drag compatibility remain unverified; the automated layout and
selection tests continue to pass.
