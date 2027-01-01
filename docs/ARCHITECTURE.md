# Architecture

One React/TypeScript frontend with plain CSS and local UI state; one Rust/Tauri 2
backend owns capture, trusted paths, persistence, exports, native dialogs, and drag.
No server, database, application network client, accounts, analytics, or cloud.

## Code and command boundaries

- `src/App.tsx` coordinates the Shelf, confirmations and capture completion.
  `Settings.tsx` and `ShortcutSettings.tsx` handle setup and preferences.
  `selection.ts` separates clicks from drags and maps destination keys.
  `layout.ts` fits balanced rows and maps keyboard navigation to those rows.
  The same mounted previews keep their bounded Blob URLs through layout, theme,
  panel and selection changes. Replacement, Clear and explicit Reload release
  the affected URLs. React never holds the set of full-resolution PNGs.
- `capture.rs` / `RegionOverlay.tsx`: live transparent selection, reused hidden
  overlay webviews, selected-region acquisition and an in-memory pending destination.
  `region.rs` validates normalized coordinates and native coordinate conversion.
- `timing.rs`: opt-in monotonic stage timings with no screenshot/application data.
- `storage.rs` and `storage/png.rs` handle versioned metadata, immutable PNG
  generations, thumbnails, settings, cleanup, collision-safe exports and validation.
- `slots.rs`: window-restricted commands, blocking filesystem workers, native
  directory dialog, native drag, and shared operation guard.
- `export.rs` encodes PNGs, stages exports and publishes them without overwriting
  existing files. `src/exports.ts` formats batch counts, errors and saved paths.
  `activity.ts` keeps the latest result and unresolved errors by operation
  in memory. An unrelated success leaves failed batches available for recovery.
- `window.rs` bounds picker geometry to the monitor work area. The existing
  main-only `desktop_view` command accepts an optional count (1–10) and named
  panel together. Rust computes the size without accepting webview coordinates
  or dimensions. Setup, Settings and Activity borrow the window temporarily.
  Only normal picker geometry goes to `picker-window.json` on hide or quit.
  Its optional display scale disambiguates overlapping physical coordinates
  on mixed-density Macs. Older files use the first matching work area.

The main window can request capture, slot views/thumbnails, Clear/count changes,
exports, configuration, and drag. Overlay windows receive only activation events,
readiness, input timing, finish, and cancel commands; screenshot bytes never enter
an overlay. Only the main window may choose a pending capture destination. Rust repeats window/slot/revision checks.
`build.rs` generates command ACLs; there are no general filesystem, clipboard,
shell, or drag-plugin grants. The frontend supplies slot IDs, never source paths.
Only the native folder dialog can choose a custom export path. CSP permits local
Blob images, with no arbitrary remote content. Standard paste shortcuts are untouched.

## Storage and recovery

Tauri’s `app_local_data_dir()/slots-v1` holds `manifest.json`, `store.lock`, and
`image-<generation>.png` / `thumb-<generation>.png`. On macOS this is
`~/Library/Application Support/io.github.karabulutumut.slotshot/slots-v1`; Windows
uses the OS LocalAppData location resolved by Tauri. `app_config_dir()/settings.json`
stores the versioned export setting (the app-data parent on macOS; the OS app-config
location on Windows). No paths depend on the checkout. Default count is five.

A Rust mutex serializes filesystem access. An OS file lock rejects parallel app
instances using the same storage. An operation lease excludes conflicting capture,
settings, export, mutation, and drag requests; a native drag retains it until its
OS completion/cancellation callback. Dropping a failed operation releases the lease.
Source generations therefore remain stable while offered to another application.

Rust validates 1–10 counts, occupied unique IDs, revisions, metadata versions,
bounded dimensions, and generation basenames. Managed metadata/images must be
regular files, not symlinks; source canonical paths must stay in the managed root.
Malformed metadata stops loading without sweeping files. Missing/unreadable sources
show a warning and can be restored or explicitly cleared. Export directories are
canonicalized and rejected inside managed image/config storage, including symlink
aliases; export destination checks repeat on use.

The first storage command opens the store under the file lock so a load failure
can reach the picker's Activity sheet. A missing `manifest.json` permits five
empty slots only if a successful directory scan finds no managed originals or
thumbnails and the open store has never seen a manifest. Before committing,
repairing a preview or sweeping files, Rust checks the disk metadata against the
loaded assignments. The first assignment may have staged its own new generation.
Missing or unreadable metadata blocks changes and cleanup. Restore the original
manifest and choose **Reload** to read it again. Generation names do not encode
slot numbers. A valid manifest, including an empty one, still authorizes normal
cleanup, so use only disposable data for recovery tests.

Replacement writes a new full PNG and a maximum 320×240 thumbnail to unique
immutable generations. `tempfile` stages on the same filesystem, syncs content,
and atomically replaces metadata/files (rename on Unix, MoveFileExW on Windows).
The new files precede metadata; obsolete generations are removed only after the
metadata commit. Unix directory entries are synced. A failed pre-commit replacement
keeps the old assignment; a post-commit cleanup error reports that the change was
committed and deletion needs retry. This is crash recovery, not a guarantee against
all hardware/power-loss/filesystem failures.

Clear/count reduction first commits the new assignments, then removes unreferenced
PNGs/thumbnails. Revision checks reject stale confirmations; reductions with occupied
slots additionally require explicit confirmation. Increasing count adds empty slots.
Startup/Reload reconciles committed metadata against owned generation names and
`.stage-` files, permanently deleting abandoned/obsolete files. Unknown files are
left alone, exports are never swept, and cleanup failures remain visible/retryable.
Deletion provides no secure erasure. Windows open-file/rename failures require
runtime testing. They surface as errors, with obsolete generations retried on
Reload/restart.

### Managed PNG validation

Originals must match their assignment and the capture limit of 64 × 1024²
pixels (256 MiB of RGBA8). For bounds W × H, Rust limits the encoded file to
`(4 × W + 1) × H + 65,536` bytes before allocating and caps the read itself.
That covers four bytes per pixel, a filter byte per row and PNG/zlib overhead.
The locked encoder falls back to stored blocks for incompressible data. Even
at one pixel wide, five overhead bytes per 65,535 input bytes use under 26 KiB.
The PNG decoder gets the same allocation budget plus strict width and height
limits. Only static RGBA8 output is accepted. Peak process memory can be higher
because the compressed file and decoded pixels may coexist.

The picker decodes previews within 320 × 240 (372,976 encoded bytes). Creation
and repair use the same aspect-preserving fit. Existing fixed 320 × 240
previews are also accepted. A missing or invalid preview gets one repair
attempt per request from a fully decoded original, using atomic replacement.
If that fails, the original stays untouched and Activity identifies the slot.
Ordinary refreshes with valid previews do not decode originals, so a good
preview can outlast damage to its source.

Save Selected decodes each original before exporting the same bytes. Drag checks
the PNG header, dimensions and end marker, then verifies the compressed IDAT
chunk's length and CRC for the encoder's usual single-chunk layout. Other
layouts take the full decode path. This catches accidental corruption without
inflating every selected screenshot. A malformed compressed stream with a
recomputed CRC can escape the fast check, and external changes after validation
are outside the operation lease. The native icon is always freshly encoded
from validated preview pixels.

## Independent exports

First-run setup offers Pictures or a native folder picker. Rust creates, syncs
and deletes a test file before storing the canonical path. Changing the folder
in Settings leaves earlier exports in place.
Opening internal storage does not resolve Pictures, which can itself be on a
disconnected drive. After setup, Capture to slot checks the saved preference
and internal manifest without accessing the destination.

Capture to file checks the folder before selection and again when writing.
Toolbar Save checks it before starting the batch and for each write. Both
require an existing directory at the configured canonical path outside managed
storage. A missing folder, regular file or redirected path fails without
changing settings or creating directories. Reconnect or choose another folder
in Settings and retry. Slotshot identifies the folder by path and cannot
distinguish another volume mounted at the same path.

Each export writes independent bytes to a unique `.slotshot-export-*.tmp` file
in the destination and calls `sync_all` before publication. With
[`persist_noclobber`](https://docs.rs/tempfile/3.27.0/tempfile/struct.NamedTempFile.html#method.persist_noclobber),
a collision retries the same file with the next `Slotshot-<timestamp>-<suffix>.png`
name. The locked crate uses an exclusive rename on macOS with a hard-link
fallback, and [`MoveFileExW`](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw)
without replacement on Windows. The hard link, if needed, refers to the staged
copy. No export links to an internal original.

On failure, cleanup attempts to remove only its own temporary file. Interruption,
volume loss or a cleanup error can leave a partial or complete temporary file,
including an extra link after publication. Treat it as private screenshot data.
After quitting Slotshot, verify your exports before removing any leftover you
recognize. Slotshot never sweeps this folder. Syncing file contents does not
guarantee survival of a power loss or a filesystem failure.

Save Selected validates one original at a time and keeps completed exports
when another slot fails. Activity shows the count, per-slot errors and saved
paths. Any failure marks the result **Needs attention**.

## Capture engine and limits

XCap 0.9.8 supplies monitor geometry on both platforms. On macOS it uses
Core Graphics window-list capture, deprecated in favor of ScreenCaptureKit.
Future OS compatibility needs validation. macOS-only Core Graphics permission
checks and AppKit window levels are platform-gated. `image` handles PNG/cropping;
`serde`/`serde_json` provide typed metadata/IPC; Tokio’s time feature bounds overlay
initialization on Tauri’s existing runtime.

Check framework load commands when updating XCap. The macOS binaries target
10.13 on Intel and 11.0 on Apple Silicon. Runtime support on older systems
still needs native validation. The [XCap 0.10.2 candidate](https://github.com/KarabulutUmut/slotshot/pull/21)
at `2c75d8c` linked ScreenCaptureKit as a required framework in both debug and
release on both architectures. [Apple introduced it in macOS 12.3](https://developer.apple.com/videos/play/wwdc2023/10136/).
This can prevent launch on older systems even when the app never requests HDR.

Selection precedes capture. Startup prewarms one hidden transparent WebView per
connected display without requesting screen permission or acquiring pixels.
Each capture enumerates only geometry, aligns/reuses those windows, removes
windows for disconnected displays, shows/focuses them, and sends a fresh session ID.
The event listener resets the selector and acknowledges visible input readiness
after two animation frames. Cold/new display initialization has a 15-second bound.
No fixed settling delay, full-display snapshot, PNG IPC, or image decoding gates
selection. There are no idle timers or retained screenshot buffers.

On pointer release, all overlay hide operations complete on the native UI thread;
visibility is checked before capture. Overlays also request content protection.
A worker checks permission and revalidates the chosen monitor’s identity/geometry.
On macOS it calls XCap’s `capture_region` with display-local points and receives
native Retina pixels. Windows adds the display’s signed desktop origin to the
physical selection exactly once. Outward rounding preserves edges. Windows
move/size remains in one main-thread callback, including DPI/bounds verification.
Capture aborts if display geometry changes during selection. Regions cannot stitch
across displays. One session supports at most 16 displays and one selected region
of at most 64 megapixels; this bounds image sizes, not peak process memory.

On Windows, XCap’s [default GDI monitor path](https://github.com/nashaofu/xcap/blob/v0.9.8/src/windows/gdi.rs)
leaves the bitmap selected during readback and accepts short reads.
[`windows_capture`](../src-tauri/src/capture/windows_capture.rs) handles this
one read directly through the already locked `windows` crate. It restores the
original bitmap in the memory device context (DC) even if `BitBlt` fails.
Slotshot requires
[`GetDIBits`](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-getdibits)
to return every top-down row before converting BGRA to RGBA. If restoration
fails, it skips the read and only deletes the bitmap after destroying its DC.
The screen DC stays on the same worker through release. A runtime leak has
not been measured.

Only that region is encoded, once. Save writes the encoded PNG independently.
Store retains its RGBA/PNG in one Rust future, reveals **Choose a slot** in the
same picker and awaits a main-window-only choice. The operation lease spans the
whole future. Session ID, phase, submitted flag, configured count, and revision
reject stale/duplicate commits. No automatic destination or overwrite authorization
flag remains. Atomic staged writes are synced and stream-verified against the
encoder output before committing; PNG dimensions are validated. Metadata commits
before obsolete PNG/thumbnail cleanup. Pre-commit failures retain the old assignment;
post-commit cleanup errors follow the existing visible retry path.

Until a slot is chosen, cancellation, quit or a crash discards the pending
capture from memory. A failed slot commit can leave unreferenced generations
or staging files. Reconciliation checks metadata before cleanup on the next
assignment, Reload or restart. [Export staging files](#independent-exports)
remain outside this cleanup.
See [measured performance and native validation](CAPTURE_PERFORMANCE.md). Apple’s
[SCScreenshotManager](https://developer.apple.com/documentation/screencapturekit/scscreenshotmanager)
and `SCStreamConfiguration.sourceRect` offer a modern screenshot path, but do not
address the measured preselection PNG bottleneck. Retaining XCap’s existing macOS
region API avoids raising the minimum macOS version. Core Graphics deprecation
remains a future compatibility limitation.

Reconfigure displays between captures. Mirroring, fullscreen Spaces, virtual desktops,
HDR/profiles, protected content, remote desktops, rotated/mixed-DPI displays, and
cursor inclusion require runtime checks. Protected content may be black/unavailable;
the backend does not request cursor inclusion. See README for permission recovery
and exact native tests. Historical capture details remain in Git history and PR #1.

## Native drag and window effects

[CrabNebula drag-rs 2.2.0](https://github.com/crabnebula-dev/drag-rs/releases/tag/drag-v2.2.0)
is called directly from Rust on the main thread. This avoids the plugin’s generic
frontend arbitrary-path API and an extra npm dependency. One `DragItem::Files`
contains validated occupied-slot PNG paths; a bounded thumbnail supplies the icon.
`DragMode::Copy` maps to NSDragOperationCopy / DROPEFFECT_COPY. Only the OS file
transfer mechanism is used; there are no system clipboard Copy/Paste operations.
Cancellation/rejection/error is reported and sources remain internal.
The frontend waits for seven logical pixels of movement before starting a
drag. It suppresses any trailing pointer click. The Rust callback returns
true only for `DragResult::Dropped`, which retires the hint in the running
picker. Cancellation and errors leave it eligible to appear again.

On Windows, drag 2.2 converts verbatim paths for the shell and returns
`InvalidShellPath` if a file cannot be resolved to a shell item. Rust reports
that failure without exposing the managed PNG path to the webview. Slotshot
validates every source before starting a drag and releases the operation guard
on startup errors. Tauri 2.13 and drag 2.2 share GTK 0.19 on Linux and BSD.
The macOS and Windows builds do not include GTK or GLib.

Native drag initialization/completion differs: macOS completes asynchronously;
Windows DoDragDrop runs a modal OS loop. The guard survives both. If an OS callback
never arrives, operations remain blocked to protect sources; quit/reopen to recover.
An accepted OS drop does not establish that a receiving app imported every file.
Test one/multiple PNGs with Finder/Explorer, ChatGPT, and common file-accepting apps.
Multiple-file acceptance is destination-dependent. No destination matrix is claimed
until those native tests have been observed.

`rfd` 0.18.0 supplies the native export folder picker with Linux features disabled.
On Intel Macs, `build.rs` weak-links the macOS 11 `UniformTypeIdentifiers`
framework used by `rfd` for save filters. The folder picker does not use those
filters.

The frontend has no filesystem or dialog permission. `tempfile` supplies cross-platform
atomic replacement and private staging files, already present transitively. No new
npm runtime package is needed; arboard and its unused clipboard dependencies are
removed.

Before native window creation, the macOS-only block in `lib.rs` overrides the main
window's Tauri `WindowEffectsConfig` in both debug and release. It requests
`LiquidGlassRegular`, then `HudWindow` fallback, active HUD state, radius 22
and RGBA(20,24,32,28) native tint.
Tauri 2.13.1 applies Regular on macOS 26+ and falls back to HUD on older macOS
(the HUD material requires 10.14+). `state` does not affect Liquid Glass;
interactive glass is not enabled. This uses the already-locked transitive
window-vibrancy 0.8.1 integration, without new libraries or effect IPC permissions.
Windows requests Acrylic. Both platforms use the same light and dark CSS surfaces
with unfiltered images and no extra blur. The system controls native materials.
CSS uses opaque colors when the webview reports reduced transparency, increased
contrast or forced colors. On macOS a transparent native title bar with hidden
title reserves space for the traffic lights above the previews. Windows retains
its native frame. No polling, material preference or storage migration is needed.

In Tauri 2.13.1, the retained `macos-private-api` flag remains a no-op (since
[Tauri 2.12.1](https://v2.tauri.app/release/tauri/v2.12.1/)). Wry 0.58.2 still uses
the private WebKit `drawsBackground` KVC key for transparency. Removing the flag
alone is insufficient for a Mac App Store API audit. Native
[`NSGlassEffectView`](https://developer.apple.com/documentation/appkit/nsglasseffectview)
and [`NSVisualEffectView`](https://developer.apple.com/documentation/appkit/nsvisualeffectview)
are public AppKit APIs; choosing them does not remove that WebView integration risk.
Mac App Store distribution needs a separate audit and potentially a different
transparency implementation. Local Apple Development signing is not notarization
or App Store approval. The glass implementation needs no material plugin.

## Shortcuts, tray, and window lifecycle

`shortcuts.rs` owns the official `tauri-plugin-global-shortcut` 2.4.1 registrations,
physical key parsing, conservative protected-key validation, duplicate detection,
pressed/released de-duplication, and a versioned `app_config_dir()/shortcuts.json`.
On macOS its global-hotkey 0.8 backend uses public Carbon shared registration.
Native tests confirmed that macOS can accept an already registered combination,
including a shared key; this cannot establish exclusive availability. Exclusive registration can suppress another app's shared registration and does
not reliably reject that shared assignment. The app retains the official plugin and tells
macOS users to choose an unused combination when another app responds. Windows
reports ordinary registration conflicts through RegisterHotKey; failures enter the
transaction rollback path. macOS supports F1–F20; Windows reserves F12 for its debugger.
No shortcut plugin command is granted to a webview. The main window receives only
restricted preference/view/recording commands. Recording listens inside the focused
Settings webview; only Slotshot's existing registered keys are forwarded to that
recorder. Focus loss/unmount ends recording. There is no keyboard monitor or
Accessibility permission. Rust registration is independent of React rerenders.

A preference transaction registers additions before removing obsolete keys, then
atomically replaces the preference file using tempfile. Any registration, removal,
or persistence failure compensates toward the previous registration set and retains
the previous configuration. Each successful OS call updates the tracked set; rare
compensation failures report affected assignments and recommend quit/reopen rather
than claim success. Startup registers each assignment independently so a single
conflict cannot disable unrelated shortcuts. Corrupt preferences are preserved,
with assignments disabled and an explanation until the user resets/configures them.
Runtime state mutexes never block the main thread while a registration worker is
waiting for that same thread.

`desktop.rs` owns the built-in Tauri tray/menu and native action dispatch. macOS uses
a 22-pixel alpha template crop-corner icon and a left-click native menu; Windows uses
the existing bundled color icon, left-click activation, and a right-click menu.
Shortcut labels update after preference transactions. Open and toggle unminimize
and focus the same webview without a storage reload. Closing prevents native
window destruction and hides the picker; explicit Quit and normal OS quit destroy
overlays and exit. The normal Dock/taskbar and native effects remain intact.

The official `tauri-plugin-single-instance` 2.5.5 initializes first, before storage
opens, and routes subsequent launches to the existing picker. The plugin holds
the instance lock through Slotshot’s `RunEvent::Exit` handler and releases it
during Tauri cleanup. macOS Dock reopen uses the same guarded open action.
The OS file lock protects slot storage independently. `--background` sets initial
visibility before native window creation. An ordinary launch shows the picker.
No autostart dependency or setting is installed.

Native capture acquires the operation lease synchronously before asynchronous
dispatch. Preparation requires setup for either destination, independent of slot
occupancy or normal multi-selection. Both native and frontend entry points use `run_capture`
and the same pending-destination flow. Native completion publishes a Rust-owned,
sequence-numbered result plus a targeted `desktop-state` event; React subscribes
then reads the current snapshot so completions are not lost during bootstrap.

Cleanup drops session/pending pixels and hides the pooled overlays. Store success
reveals/selects the committed slot; cancellation/failure and Save restore the prior
hidden/visible/minimized state. Explicit quit destroys overlays. Source mutations,
settings, exports, native drags and further captures remain excluded by the lease.
Main-only destination commands replace the obsolete snapshot command/grant. Overlay
event listen/unlisten permits native activation; general filesystem, arbitrary
window, emit, shortcut-plugin, tray and shell permissions are not granted.

The two new Rust plugins provide OS hotkey registration and second-launch IPC;
Tauri's `tray-icon` feature uses its already-locked tray/menu libraries. Cargo.lock
adds their required transitive packages; npm runtime dependencies and lockfile are
unchanged. No app server, daemon, or additional persistent application process is
introduced. The embedded OS WebKit/WebView2 subprocesses remain normal webview
infrastructure.

Idle operation is event driven: no recurring timer, screenshot loop, clipboard
monitor, or retained inactive capture snapshot. The hidden picker intentionally
keeps its webview, React state, bounded thumbnails, and Rust metadata alive for fast
reopen. Dropping/recreating that webview could reduce memory but would lose local UI
state and require reloads; it is not implemented. RSS measurements must distinguish
the main process from shared OS WebKit helpers and are not peak-memory guarantees.

## Task 004 validation

On macOS 26.6.2, the canonical app was rebuilt through `npm run app:test:mac`
with the existing Apple Development identity, unchanged identifier/designated
requirement, strict signature verification, and a verified canonical executable.
The user confirmed physical Store from another app reveals the full-slot explanation,
the reassigned picker toggle works, and the menu bar icon is visible. Settings
recording/reassignment, duplicate rejection, Escape cancellation, and resetting
defaults were exercised; preferences persisted through quit/reopen and rebuilding.
A real 2712 × 1769 Save to Device export completed without changing any internal
slot or the manifest, and subsequent Escape closed overlays and restored the picker.
Screen Recording access worked without reauthorization. Cmd+Q terminated the PID;
close left it running. A forced second launch revealed the existing picker.

The final official-plugin build passed `npm ci`, frontend check/build (34 tests),
Rust formatting, locked Clippy with warnings denied, 32 Rust tests, and the locked
debug/no-bundle build. Tests cover parsing/defaults, persistence, independent startup
registration failures, transactional reassignment/rollback, repeat presses and the
operation lease, lifecycle decisions, first-empty/full-slot validation, replacement
confirmation/revision checks, export independence, and visibility restoration.
Policy/unit tests do not establish every native workflow.

Two `ps` snapshots of the final Debug main process observed 0.0% reported CPU in
both states, about 102 MiB RSS visible (104480 KiB) and 104 MiB hidden (106096 KiB).
These are approximate spot measurements, not an extended benchmark or a peak claim,
and exclude separate OS WebKit helper processes. Hiding retains the same webview,
React state and bounded thumbnails; it does not promise to reduce RSS. No persistent
capture buffer or polling loop is added.

Hashes of all ten pre-existing PNGs/thumbnails, the manifest and original export
settings remained unchanged. Defaults were restored to 1/2/3 after shortcut tests;
the independent test export was retained. macOS shared-key conflicts are not reliably
reported by the OS, as described above. Native background Store success/selection
with a free slot, hidden Save completion/cancellation, `--background` startup,
explicit tray Quit, long idle measurements, multiple monitors, receiving-app drag,
older macOS, and Windows runtime remain unverified. Existing five occupied slots
were preserved. No Windows runtime claim follows from CI compilation.

## Earlier validation status

Task 003B.4 used only the canonical `~/Applications/Slotshot.app` on macOS 26.6.2,
rebuilt by `npm run app:test:mac` with the existing Apple Development identity,
strict bundle verification, and verified executable path. A real 2698 × 1086 PNG
was captured into empty slot 4 without another permission grant; its full PNG,
thumbnail, and assignment survived normal quit/reopen. Original occupied assignments,
PNGs, thumbnails, and settings were unchanged; only the manifest gained the test
capture. The normal Settings sheet, enabled/disabled actions, native zoom/restore,
and geometry retention were observed. Regular produced a dark, readable surface
with Reduce Transparency on; the original off setting was restored. The user
confirmed enabled and disabled labels were readable over light and dark backgrounds
on the actual desktop, since isolated automation snapshots cannot establish that.

`npm ci`, frontend check/build (24 tests), Rust formatting, locked Clippy with
warnings denied, 21 Rust tests, and the locked debug native build passed. The
removed 22nd Rust test belonged only to the deleted experiment. Storage, capture,
export, native drag, and selection implementations retain their existing behavior
and test coverage. No source image or separately exported PNG was replaced/deleted.
Windows/older-macOS runtime, receiving-app multi-file drag compatibility, display
hot-plug/mixed-DPI behavior, and controlled performance measurements remain
unverified in this task. Compilation alone is not native runtime evidence.
