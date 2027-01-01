# Slotshot product requirements

Stage 4 brings the existing file-based workflow to the [Shelf](DESIGN.md).
The two capture destinations keep their original semantics. **Capture to slot**
is Store in Slot and **Capture to file** is Save to Device.
Native compatibility still requires the runtime validation in [README](../README.md).
Slotshot stays local-only: no server, accounts, database, analytics, or cloud storage.

## Capture and reuse

1. Choose an export directory during first-run setup, offering OS Pictures as the
   default. Settings changes the directory and slot count (1–10, default 5).
   After setup, Capture to slot must work without contacting the export folder,
   including after a restart with the drive disconnected.
2. **Capture to slot** starts region selection regardless of slot occupancy.
   The existing picker enters **Choose a slot** mode after release. A plus marks
   an empty destination and **Replace** marks an occupied one. One click on any
   configured slot stores/replaces immediately, with no confirmation or automatic
   assignment. Keys 1–9 and 0 (slot 10), or focused Enter/Space, choose a destination.
   Escape cancels the pending screenshot. Each slot stores one full-resolution PNG
   and a generated thumbnail. Ordinary selection/dragging never replaces content.
3. **Capture to file** captures directly to the configured export folder without
   changing slots. Both destinations select over the live desktop, hide every
   overlay, then capture only the chosen rectangle. Escape or Cancel preserves
   existing files. No cross-display stitching or frozen-background capture.
4. Select with click, Shift ranges, or Cmd (macOS) / Ctrl (Windows) individual
   toggles. Drag an unselected preview directly to offer that file. Dragging
   a selected image preserves the group and starts one native file drag
   for all selected occupied PNGs. Empty slots
   offer no files. Copy semantics preserve internal sources.
5. Toolbar **Save** exports selected occupied slots as independent PNG files,
   without overwriting earlier exports. Keep every successful file. In Activity,
   distinguish full, partial and failed saves and explain how to address failures.
   **Clear** permanently removes selected internal images and thumbnails after
   confirmation; separately exported files remain independent.

Both save actions must publish only complete, synced PNGs under unused names.
If the destination becomes unavailable, keep the configured path and tell the
user to reconnect the drive or choose another folder. Never recreate the path
or silently switch destinations.

## Binding slot lifecycle

| Action          | Result                                                                                                                                |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| Restart         | Restore slot count, assignments, full-resolution PNGs, and export setting.                                                            |
| Replace         | Commit the new PNG/thumbnail and metadata safely before deleting previous files.                                                      |
| Clear           | Permanently remove selected PNGs/thumbnails; leave numbered empty slots.                                                              |
| Increase count  | Keep existing images; add empty slots.                                                                                                |
| Decrease count  | Confirm if affected slots are occupied; delete all images/thumbnails above the count. Cancel leaves count/files unchanged.            |
| Cleanup failure | Show an error, retain retry information on disk, retry with Reload/restart. Never claim files were removed while deletion is failing. |
| Export          | Independent PNG copies; later slot changes never delete or modify them.                                                               |

Do not silently retain screenshots in hidden/removed slots. Thumbnails are
regenerable derivatives, never the only content copy. Deletion means ordinary
filesystem deletion, without a secure-erasure guarantee.

## Picker and boundaries

Keep numbered previews in place across browsing, destination choice and
selection. One bottom toolbar changes with the task. Selection shows a blue
outline and checkmark on each selected image, a count, **Save**, **Clear** and
**Deselect**. Escape returns to browsing. Follow system appearance, preserve
native resizing and provide keyboard access throughout. Dragging files out is
the primary transfer action. No thumbnail context menus or reordering. Native
effects and receiving-app support differ by platform.

No system clipboard Copy/Paste, paste simulation, clipboard monitoring/restoration,
or interception of standard Cmd/Ctrl+V. No screenshot bytes in browser persistence.
Use thumbnails, bounded capture memory, and event-driven idle behavior; measure
resource usage before making performance claims.

## Global shortcuts and background lifecycle

Capture to slot, Capture to file and Show or hide picker have independent
shortcuts. Initial defaults are Control+Option+Shift+1/2/3 on macOS and
Ctrl+Alt+Shift+1/2/3 on Windows. Settings records combinations, cancels with Escape,
disables individual actions, and resets defaults. Rust validates duplicates,
modifier-only/invalid input, and protected editing/system combinations before
registration. Failed reassignment retains the previous preference and restores
registrations; exceptional OS rollback errors are reported. One unavailable default
must not disable the other actions. Preferences live locally across restarts.

Native and button captures share the capture-first destination mode. Successful
Store reveals/selects the committed slot; background Save leaves the picker hidden
and changes no slots. Cancellation/failure restores prior visibility. First-run
export setup precedes either destination. One operation lease protects the whole
selection, pending screenshot, and commit: repeated actions cannot queue captures,
raise the picker over overlays, or choose a destination twice. Pending pixels live
only in bounded Rust memory and disappear on cancellation, quit, or crash.

Region selection is performance-critical: target warm input readiness below 300 ms
and p95 below 500 ms where practical. Measure at least 20 warm captures separately
from first capture after launch; report actual results and platform limits in
[the capture performance record](CAPTURE_PERFORMANCE.md). No continuous recording,
background screenshot acquisition, polling, or full-display screenshot caching.

Closing hides the picker; explicit Quit terminates Slotshot. Native minimize stays
unchanged. Ordinary launch shows the picker; `--background` starts hidden. A second
launch focuses the existing instance, with the existing storage lock retained.
No autostart, hidden Dock policy, keyboard monitoring, or Accessibility grant is added.
The native menu bar/notification menu contains Open Slotshot, Capture to slot,
Capture to file, Settings and Quit Slotshot. On macOS, click the icon to open
its menu. On Windows, left click opens the picker and right click opens the menu.

Installation and updates are manual. Automatic updates, editing, annotations,
installers and signed distribution are outside the current scope.
