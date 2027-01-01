# Slotshot

A local screenshot utility for macOS and Windows. Both platforms share one
Rust/Tauri 2 backend and one React/TypeScript frontend with Vite and plain CSS.
Slotshot works offline without a server, accounts, database, telemetry,
or cloud services. Installation and updates are manual. There is no automatic
updater or downloadable release.

## Current application

The Shelf follows the system light or dark appearance. It opens at 592 × 146
logical pixels of content with five slots. Resize it in either direction.
Slotshot remembers the normal picker size and position on hide or quit.
On first run, choose Pictures or another existing folder for exports.

- **Capture to slot** starts region selection. Then choose a numbered slot.
  A plus marks an empty destination. **Replace** overwrites an occupied slot
  immediately. Use keys 1–9 and 0 for slot 10, or arrows and Enter/Space.
  Escape cancels either step. After setup this works with the export drive offline.
- **Capture to file** saves a new region directly to the chosen folder.
  **Save** in the selection toolbar exports the selected originals as separate
  PNGs. For a partial save, check Activity for completed files and failed slots.
  Reconnect an unavailable drive or change folders in Settings, then retry
  only the failed slots.
- Drag a thumbnail directly to another app. To offer several files together,
  click to select, Shift-click for a range, and Cmd-click on macOS or Ctrl-click
  on Windows to toggle individual screenshots. Drag any selected image.
  The originals stay in Slotshot. Escape or **Deselect** clears the selection.
- **Settings** changes the folder and slot count (1–10). Click the folder name
  to read its full path. The app keeps full-resolution PNGs and bounded previews
  in OS application data across restarts. Clearing screenshots and removing
  occupied slots require confirmation and permanently delete their PNGs and
  previews. Separate exports survive. Use **Reload** in Activity to retry
  preview failures or cleanup.

There are no Copy/Paste controls, system clipboard integration, standard paste
shortcut interception, thumbnail context menus, or reordering. Editing, release signing, and distribution remain out of scope.
See [product rules](docs/PRODUCT.md), [architecture and limitations](docs/ARCHITECTURE.md),
and [approved design](docs/DESIGN.md).

## Global shortcuts and background operation

Slotshot registers these conservative initial shortcuts independently in Rust:

| Action              | macOS                  | Windows          |
| ------------------- | ---------------------- | ---------------- |
| Capture to slot     | Control+Option+Shift+1 | Ctrl+Alt+Shift+1 |
| Capture to file     | Control+Option+Shift+2 | Ctrl+Alt+Shift+2 |
| Show or hide picker | Control+Option+Shift+3 | Ctrl+Alt+Shift+3 |

Open Settings → Shortcuts, click a keycap and press a combination. Escape
cancels recording. Use the switch to disable an action. **Reset** restores
all three defaults together. Changes persist across restarts. Use at least
two modifiers including Control or Command with a letter, number, or function key.
Standard editing/quit keys and known OS screenshot/session combinations are rejected;
Windows-key combinations are reserved on Windows. Keys refer to physical positions,
so labels can differ from the character produced by a non-US keyboard layout.
macOS supports F1–F20; Windows reserves F12 for its debugger.

Duplicate assignments are rejected. If the OS reports a registration conflict,
Slotshot retains the previous assignment and explains the error. On macOS the OS
can accept combinations shared by other apps without reporting a conflict; Settings
explains this limitation. Choose an unused combination if another app responds or
Slotshot does not receive it. Slotshot does not claim exclusive ownership or suppress
other apps' shared shortcuts. A reported startup conflict
marks just that shortcut unavailable; the others and tray actions continue working.
OS-reserved/user-customized shortcuts and third-party tools vary: no default can be
guaranteed available on every machine. Release and press again after changing a key.

The macOS menu bar has a monochrome template icon that follows system appearance;
click it for the minimal native menu. On Windows, left click the notification icon
to open the picker and right click for its menu. Both menus offer Open Slotshot,
Capture to slot, Capture to file, Settings, and Quit Slotshot, with shortcut labels.
Closing the picker hides it; shortcuts and the tray remain active. Explicit Quit
(and Cmd+Q on macOS) exits. Minimize remains native. Dock/taskbar behavior is retained.
A normal launch shows the picker; reopening focuses the existing instance without
reloading slots. An explicit `--background` launch starts with the picker hidden.
No launch-at-login behavior is installed.

Shortcut, tray, and button captures share the same capture-first workflow, even
when every slot is occupied. Capture to slot reveals the picker for destination
selection, then selects the committed slot. Capture to file changes no slot and
remains hidden when started hidden. Escape/failure restores the previous visible,
hidden, or minimized state. All entry points share an operation lease and storage
revision validation. Repeated actions cannot queue captures or commit a destination
twice. First-run export setup still precedes capturing.

## Native validation and limitations

If `manifest.json` is missing while managed PNGs remain, Slotshot preserves the
files and shows **Needs attention**. Restore the original manifest, then choose
**Reload** in Activity. Slotshot cannot infer assignments from filenames.
If a preview is missing or damaged, Slotshot tries to rebuild it from its
original. When that fails, Activity identifies the affected slot. Other slots
remain usable, and Save reports each failed export alongside successful ones.

Both save actions write and sync a temporary file in the chosen folder before
publishing a complete PNG under an unused name. A crash or disconnection can
leave a `.slotshot-export-*.tmp` file containing screenshot data. Slotshot
never sweeps your export folder. Check [export recovery](docs/ARCHITECTURE.md#independent-exports)
before removing leftovers.

Use a disposable OS account with separate app data, settings and exports for
native testing. Changing only the export folder leaves slot storage shared.
See [storage and recovery](docs/ARCHITECTURE.md#storage-and-recovery).

Transparent region overlays appear over the live desktop before screen acquisition.
On release, the native UI thread hides every overlay. Slotshot then captures only
the selected rectangle at native resolution using XCap on macOS and GDI on
Windows. No screen images are cached.
Regions stay on their originating display; content is sampled at release time. macOS requires
Screen Recording permission. Multi-monitor/mixed-DPI fidelity, Windows runtime,
and receiving-app drag compatibility require native testing; compilation alone
is not runtime evidence. Destination apps may accept only one file or reject drops.

The macOS translucent webview in the locked Tauri/Wry stack uses a private
WebKit transparency key. The `macos-private-api` feature/configuration is retained,
but is a no-op in Tauri 2.12.1 and newer; removing that flag alone does not remove
the private API use. Mac App Store distribution needs a separate API audit and
potential transparency changes. Windows uses Acrylic where supported; appearance
depends on OS and accessibility settings. Window controls and resizing stay native.

The Shelf requests **Liquid Glass Regular** on macOS 26+, HUD vibrancy on
earlier macOS versions and Acrylic on Windows. The system controls native
transparency. The Shelf also uses an opaque surface where the webview reports
reduced transparency or increased contrast. See the [design notes](docs/DESIGN.md)
for sizing, keyboard behavior and native limitations.

Task 003B.4 validation on macOS 26.6.2: the canonical app rebuilt with the same
Apple Development identity and passed strict signature verification. A real
2698 × 1086 PNG was stored in previously empty slot 4 without reauthorization,
then restored with its thumbnail after normal quit/reopen. Existing screenshot
PNGs, thumbnails, settings, and occupied assignments were unchanged; the manifest
only gained the test capture. Native zoom/restore and the normal Settings sheet
worked. Regular remained readable with Reduce Transparency enabled; that OS
setting was restored off. The user confirmed enabled and disabled labels were
readable over light and dark desktop backgrounds. Windows and older-macOS runtime,
receiving-app multi-file drag compatibility, and display edge cases remain unverified.

Task 004 local validation: 34 frontend tests, 32 Rust tests, formatting, locked
Clippy, frontend/native builds and the canonical signed workflow passed. Physical
background Store/full-slot handling, picker toggle, and the menu bar icon were
confirmed by the user. A real Save to Device PNG completed without slot changes;
Escape cleanup, Cmd+Q, close-to-background and second launch were exercised.
Existing screenshots, manifest and export settings were preserved; defaults were
restored after testing. Final Debug main-process spot measurements were 0.0%
reported CPU and approximately 102 MiB RSS visible / 104 MiB hidden, excluding
separate WebKit helper processes. Hiding retains the webview and thumbnails.
See [validation details and remaining native checks](docs/ARCHITECTURE.md#task-004-validation).
Windows runtime and macOS shared-shortcut conflict detection remain limitations;
CI compilation does not prove native behavior.

Task 004.1 signed macOS measurements: 20 warm Save to Device captures improved
from **2,424 ms median / 2,441 ms p95** to **67 ms / 92 ms** from native command
receipt to visible, focused, painted input readiness. First capture after launch:
2,452 ms before / 56 ms after (overlays prewarm at launch). Two physical hotkey
samples measured 78 ms and 47 ms. The user confirmed fast shortcut/tray selection
and slot clicking. See [measurement method, resource impact, and remaining checks](docs/CAPTURE_PERFORMANCE.md).
Clear and occupied slot-count reduction retain their existing confirmations.

## Prerequisites

- Node.js 24 or newer and npm 11 or newer. `.nvmrc` selects Node 24 for development
  and CI. Run `nvm use` if you have nvm installed. The lockfile supplies TypeScript
  and the Tauri CLI through `npm ci`.
- Stable Rust 1.92 or newer via [rustup](https://rustup.rs/), including Cargo,
  rustfmt, and Clippy.
- **macOS:** Xcode Command Line Tools (`xcode-select --install`) or full Xcode,
  with its initial setup and license acceptance completed.
- **Windows:** Visual Studio Build Tools with **Desktop development with C++**,
  a Windows SDK, and the Microsoft Edge WebView2 Runtime. Use the Rust MSVC
  toolchain (`stable-x86_64-pc-windows-msvc` on x64 Windows).

Follow the official [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)
for installation and platform details. These tools can be substantial downloads
and are not installed by this repository. Minimum OS versions still need
native testing. Linux and mobile are outside the current product scope.

## Set up the checkout

For a new checkout, clone the repository and install its locked dependencies.
For an existing checkout, run `npm ci` from the repository root.

```sh
git clone https://github.com/KarabulutUmut/slotshot.git
cd slotshot
npm ci
```

Use [checks and builds](#checks-and-builds) to validate without launching or
installing Slotshot. For hands-on testing, follow the
[isolation precautions](#native-validation-and-limitations) first. On Windows,
`npm run tauri -- dev` starts Vite and opens the native desktop window.
The initial Rust build downloads and compiles
native dependencies and may take several minutes. Missing `cargo` or `rustc`
means Rust must be installed and available on your terminal's PATH.

### One macOS testing app

Run the following command from the repository root only when you intend to
**replace and launch** the test account's `~/Applications/Slotshot.app`.

```sh
npm run app:test:mac
```

Test **only `~/Applications/Slotshot.app`**, bundle identifier
`io.github.karabulutumut.slotshot`, executable `Contents/MacOS/slotshot`.
The command rebuilds the current source with production frontend assets in a
Debug `.app` bundle using locked Rust dependencies, signs/verifies the whole bundle,
installs at that exact path, opens it, and verifies the running executable path.
It builds no Release, DMG, installer, updater, or notarization package. The Swift
helper is development tooling using AppKit from the existing Xcode prerequisites;
it adds no application dependency or permission.

An existing canonical instance receives a normal quit request before replacement;
there is a ten-second timeout and no force kill. Finish/cancel active captures or
drags before running the command. Other running Slotshot builds cause an error:
quit them manually first. Do not launch the old Debug/Release bundles or use
`tauri dev` for macOS permission testing. Existing Release bundles are untouched;
the reproducible Debug bundle is replaced directly, without archiving it.
The previous canonical bundle stays temporarily in
`~/Applications/.slotshot-update/previous/Slotshot.app`. Only after the installed
replacement passes strict code-signature verification and a native launch check
is that backup removed, along with the empty update directory. Successful repeated
runs leave one canonical installed app and no persistent update backups.

A rename, installed-signature, or launch failure restores the prior app after
normally quitting the failed replacement; the failed staging bundle stays in the
fixed `.slotshot-update` directory for inspection. If quitting or rollback fails,
both bundles remain available there/at the canonical path. Build/signing failures
leave the prior canonical app installed. The script never force-kills an app.

An interrupted update or leftover `.slotshot-update` causes the next run to stop
before changing bundles; it never sweeps recovery files. Confirm no build or
alternate Slotshot process is running, inspect the exact staging/recovery paths,
and restore `previous/Slotshot.app` if the canonical app is missing or unusable.
Verify the canonical bundle before removing a leftover update directory. An empty
`src-tauri/target/.app-test-mac-lock` from an interrupted run also requires that
process check before manual removal. Legacy `.slotshot-previous-*` and
`.slotshot-staging-*` directories are never automatically swept: inspect their
contents, ownership, identifier, and process use first. Unknown files and linked
paths are refused. The installer does not delete screenshot slots, preferences,
exports, certificates, Keychain identities, or TCC permissions. The app keeps
the same identifier and data path, so the [isolation guidance](#native-validation-and-limitations)
still applies when the script launches it.

The script selects the sole valid **Apple Development** identity in your keychain.
Inspect identities with `security find-identity -v -p codesigning`. If there are
multiple, select the same certificate consistently using its SHA-1:

```sh
SLOTSHOT_SIGNING_IDENTITY="CERTIFICATE_SHA1" npm run app:test:mac
```

If none is available, the command clearly reports an **ad-hoc fallback**; you can
also select it explicitly with `SLOTSHOT_SIGNING_IDENTITY=-`. The complete bundle
is still sealed/verified, but its hash-based identity changes with code changes:
**Screen Recording permission persistence is not guaranteed with ad-hoc signing**.
For stable development signing, add your Apple account in Xcode → Settings →
Accounts → Manage Certificates → Apple Development. The certificate **and private
key** must be in an accessible keychain and appear as a valid codesigning identity.
Unlock that keychain and approve `codesign` key access yourself if macOS asks.
A free personal development account can be used for local testing; this is not
notarized distribution. See [Apple's certificate instructions](https://developer.apple.com/documentation/xcode/sharing-your-teams-signing-certificates)
and [Tauri's signing documentation](https://v2.tauri.app/distribute/sign/macos/).
An explicitly selected missing/invalid identity fails instead of silently falling
back. Missing toolchain/dependencies, ambiguous identities, an unrelated/symlink
destination, a running alternate build, or installation/signing failures stop the
command with an error. Do not use `sudo` to run it.

### macOS Screen Recording troubleshooting

The Task 003B.1 diagnosis on macOS 26.6.2 reproduced both Core Graphics preflight
and request returning false, before XCap was called. TCC logged **"Failed to match
existing code requirement"** for `io.github.karabulutumut.slotshot` and
`kTCCServiceScreenCapture`: the stored grant required a previous binary hash.
Both old Debug and Release bundles had linker-only ad-hoc signatures, different
hash-based designated requirements, an unbound Info.plist, no team identity, and
failed whole-bundle signature verification. Their plist bundle identifiers and
executable names were identical. The verified failure was a stale code-identity
grant, not evidence of a capture-engine failure or an incorrect bundle identifier.
A fixed path plus stable certificate signing addresses the changing identity;
switching from the old signature still needs a one-time grant refresh.
Apple explains how [designated requirements identify successive app versions](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements).

If capture says **"Screen Recording access was not granted"**, check the running
executable shown in the error. Use this one-time recovery for the old grant:

1. Build/install with `npm run app:test:mac`, then fully quit Slotshot with Cmd+Q.
2. Open **System Settings → Privacy & Security → Screen & System Audio Recording**
   (called **Screen Recording** on older macOS). Remove only the stale **Slotshot**
   entry using the minus button. Do not remove grants for other apps.
3. Add **`~/Applications/Slotshot.app`** with the plus button. In the file chooser,
   Cmd+Shift+G lets you enter that exact path. Enable its screen recording switch;
   do not select a bundle from `src-tauri/target`, a backup, or the raw executable.
   If macOS requires authentication, complete it yourself.
4. Reopen that exact app and retry **Capture to slot** into an empty slot. Fully
   quit/reopen again if macOS requests it. On a clean account, the capture request
   may first offer to open System Settings; authorize the same canonical app.

This is a user-controlled refresh of Slotshot's grant; the build command never
runs `tccutil reset` or reads/writes the TCC database. No Gatekeeper/SIP changes,
Full Disk Access, microphone, Accessibility, or terminal permission grants are
required by this workflow. Certificate renewal/team changes or OS privacy policy
can still require reauthorization even with stable signing.

**"Screen capture backend failed after the permission check passed"** is a
different failure: the permission gate succeeded and XCap returned an error.
Record that underlying error and macOS/display setup; refreshing a grant is not
proof of a backend fix. Real region capture and storage must be verified manually
after permission is granted; successful signing/building alone does not prove capture.

Task 003B.1 validation on this Mac: Apple Development signing and strict bundle
verification passed; the canonical command rebuilt, replaced, and launched the
correct path repeatedly. After the user refreshed the stale grant, a real
2715 × 1686 PNG was stored in slot 1. A further rebuild/relaunch preserved its PNG,
thumbnail, metadata, and preferences byte-for-byte, and capture succeeded again
(2355 × 1347 PNG in slot 2) without another permission refresh. The captures remain
local and are not committed. This verifies this Mac's workflow, not Windows,
other display configurations, ad-hoc permission retention, or certificate renewal.

### Frontend preview without Rust

```sh
npm ci
npm run dev
```

Open `http://127.0.0.1:1420`. Native actions are disabled in a browser; this
preview does not validate native APIs.
Vite binds to loopback and uses a fixed port; stop another process using port
1420 before starting it. There is no production web server.

## Checks and builds

```sh
npm run check
npm run build
```

`check` runs TypeScript on the frontend and Vite configuration, ESLint with zero
warnings allowed, Node tests and Prettier verification. `build` checks types and creates
production frontend assets in `dist/`. Use `npm run format` to format supported
files; Rust uses rustfmt separately.

With native prerequisites installed, also run:

```sh
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
npm run tauri -- build --debug --no-bundle -- --locked
```

`npm test` covers selection, layout, shortcuts and macOS workflow safety.
`cargo test` covers capture coordinates/readiness, slot lifecycle/recovery, exports,
trusted drag inputs, symlinks, and operation locking. The final command
compiles a debug desktop executable without packaging or signing. For a local
release build, use `npm run tauri -- build --no-bundle -- --locked`; signed distribution
and installers are outside the current scope. By default the local release
executable is `src-tauri/target/release/slotshot` on macOS and
`src-tauri/target/release/slotshot.exe` on Windows. These commands do not
install or launch the app.

`package-lock.json` and `src-tauri/Cargo.lock` pin npm and Rust dependencies.
Use `npm ci` and `--locked` for native checks/builds so validation cannot silently
change dependency resolution. Regenerate lockfiles only for intentional dependency
updates; do not handwrite them.

For documentation-only changes, validate changed Markdown formatting, local links,
specification consistency, and `git diff --check`; dependency installs, application
builds, and native smoke tests are not required. See [AGENTS.md](AGENTS.md).

The [CI workflow](.github/workflows/ci.yml) runs on pull requests, pushes to
`main`, and manual dispatches. Both macOS and Windows jobs check the frontend,
run rustfmt, Clippy, and Rust tests, then compile the desktop app. Runners supply
Xcode or MSVC/Windows SDK/WebView2. CI does not launch the GUI, validate native
workflows, publish a release, or install an app on your machine.

[CodeQL](.github/workflows/codeql.yml) scans Rust, JavaScript/TypeScript, and
GitHub Actions on pull requests into `main`, pushes to `main`, a weekly schedule,
and manual dispatches. Dependency-only pull requests run the same checks.
Merging into `main` requires both desktop jobs and all three CodeQL jobs on
an up-to-date branch with review conversations resolved.
Keep action references pinned to full upstream commit SHAs when updating workflows.

[Dependabot](.github/dependabot.yml) checks npm, Cargo, and GitHub Actions weekly.
It groups minor and patch updates for Tauri separately from routine updates in
each package manager. Security updates remain independent.

Review `npm-tauri` and `cargo-tauri` together. Keep the major and minor versions
of [`@tauri-apps/api` and the Rust `tauri` crate](https://v2.tauri.app/develop/updating-dependencies/)
aligned. Check `drag` for compatible GTK bindings when updating Tauri. If either
side would break the build alone, combine the compatible changes in one PR with
both lockfiles. Verify the merged versions before closing superseded PRs.

## Native acceptance after Stage 4

Personal testing is deferred until after Stage 4. The isolated Tauri 2.13 macOS
session used synthetic files without Screen Recording access. Real region
capture, physical drag transfers and global shortcut delivery remain unverified
on that build. Earlier measurements above refer to earlier builds.

Use disposable data on the MacBook first, then repeat the checks in one Windows
session including the GDI measurements below. Record the OS, hardware, displays
and receiving app versions. Earlier native results do not validate the Shelf.

- In both appearances, inspect the five-slot Shelf, destination targets,
  selections and Settings. Check native movement and resizing, contrast over
  busy backgrounds, reduced transparency and motion, and the close control.
  Verify Settings fits or scrolls, shows long paths, returns focus and restores
  the picker size. Check 1, 5 and 10 slots, a custom resize and a missing display.
- Start normally and with `--background`. Check focus, a second launch, hiding
  the picker, tray actions, Quit, immediate relaunch and shortcut release.
  Test all three shortcuts from another app, reassignment, conflicts and Escape.
- On Apple Silicon and Intel, check Screen Recording denial and grant persistence,
  Dock reopen, menu contrast and Control-click, and older macOS window effects.
- On Windows, check WebView2 focus, Alt+Tab, Acrylic fallback, tray left/right
  clicks, fractional DPI, long paths and rejected drops. A shell error must
  keep managed paths private. Try folder names with spaces and non-ASCII text
  on both systems, including cancellation and focus restoration.

### Capture, storage and transfer checklist

1. From the repository root in the test account, run `npm ci` after dependency
   changes. On macOS, quit alternate builds and use `npm run app:test:mac` for
   the signed test bundle with production assets and CSP. On Windows, follow
   [the native development instructions](#set-up-the-checkout).
2. On first run, choose **Use Pictures** or **Choose Folder…**. Cancel the folder
   dialog once and verify setup stays open. Open Settings, change folder, and
   change the slot count from 5 to 10 and back while empty.
3. Prepare non-private colored shapes/text in another window. Click **Capture to
   slot**, drag a region and release, then click an empty slot in **Choose a slot**.
   On macOS, grant Screen Recording access to the test account's canonical
   app if requested. Inspect pixel dimensions, sharpness and focus restoration.
4. Start **Capture to slot** with every slot occupied. Escape during region selection,
   then repeat and Escape during destination selection; existing files must remain.
   Repeat using Cancel. Complete capture and click an occupied disposable test slot
   once: no confirmation or second click. Verify its previous PNG/thumbnail are
   deleted after commit. Test keys 1–9, 0 for slot 10, arrows and Enter/Space.
5. Populate slots 2 and 5. Test plain click, Shift ranges in both directions,
   individual toggles (Cmd on macOS, Ctrl on Windows), dragging an already
   selected group, and keyboard access.
   Resize narrow and wide. Check that the previews stay in place as the toolbar
   changes, that Tab and the arrow keys reach each slot and action, and that
   Escape cancels only the innermost interaction. Check that context menus
   and reordering remain unavailable.
6. Save selected slots twice. Open the PNGs in a local image viewer and check
   content, sharpness, colors, dimensions and distinct filenames. Capture with
   **Capture to file** and confirm an independent export without populating a slot.
   Repeat from the tray and shortcuts with the picker hidden or minimized.
   Check focus and visibility after a successful capture and after Escape.
7. Cancel a drag and try a rejected target. Deselect and check that the first-use
   hint returns when there is room. Drag one synthetic screenshot, then a group,
   to Finder or Explorer and a second local file receiver. Verify file count,
   PNG contents and dimensions. Only a successful drop should retire the hint
   for the session. Internal sources must remain intact. Check that Clear,
   replacement and slot count changes are blocked during a drag and work again
   afterward. Retry the drag.
   Track ChatGPT desktop as a separate receiver check. Leave it pending if
   testing would send or upload a file.
8. Reduce the count to 3 while slot 5 is occupied. Cancel first: count and files
   stay intact. Confirm next: slot 5’s PNG and thumbnail must disappear. Increase
   to 5 again: slot 5 must be empty. Clear selected occupied slots after confirming.
   Verify all earlier exports remain unchanged.
9. Quit/reopen with occupied slots and check count, assignments, thumbnails, and
   export folder persistence. Inspect the managed location described in
   [architecture](docs/ARCHITECTURE.md#storage-and-recovery) if testing cleanup.
   Never use personal/private captures for destructive failure tests.
10. Repeat reversed drags and edge captures on Retina/external displays, including
    displays above/left of primary and mixed scaling. A 100-point region on a 2×
    capture should be 200 pixels. Inspect for clipping or captured overlay UI.
    Reconfigure displays only between captures. Check recovery after closing an overlay.
11. In the disposable account, disconnect the export drive before launch and
    during a **Capture to file** selection. Test **Capture to slot** from the
    picker, tray and shortcut. Verify that both save actions give recovery guidance, keep the
    configured path and work after reconnection or a folder change. Try mixed
    and failed batches, write errors, interruption and cleanup retry. Check
    Activity, existing files and selection. No partial file should have a final
    PNG name. Test permission denial only in the isolated account.
12. Quit Slotshot when done. Confirm no duplicate processes or windows remain
    and no global shortcut is still active.

### Windows capture checks in the same post-Stage 4 session

- Capture a known color pattern with both destinations. Try odd widths, reversed
  drags and edges on mixed-DPI displays, including one above or left of primary.
  Compare the PNGs pixel by pixel with the expected crop. Check dimensions,
  orientation, colors, alpha, clipping to one display and absence of overlays.
- Repeat captures and cancellations. After a capture failure, check Activity,
  unchanged slots and exports, and a successful retry without restarting.
- Warm up both paths and let the picker settle. Record the Slotshot process's
  [GetGuiResources](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getguiresources)
  count with `GR_GDIOBJECTS`. Repeat equal batches of captures and cancellations,
  returning to the same picker state and allowing the same settling time before
  each reading. Record counts and batch sizes to check for sustained growth.

## Contributing and license

Use regular feature branches in the primary local checkout; see [AGENTS.md](AGENTS.md).
Keep changes small and document unverified behavior. Historical Task 002 details
remain in Git history and [PR #1](https://github.com/KarabulutUmut/slotshot/pull/1).
Slotshot is licensed under the [MIT License](LICENSE).
