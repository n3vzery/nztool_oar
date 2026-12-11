# Changelog

All notable changes to nztool_oar are documented here.

## Unreleased

### Changed

- Updates: the GitHub update mirror moved from `sambukuper/nztool_oar` to `n3vzery/nztool_oar`. Builds from this commit check the new address; already released builds keep checking the old one until they update through GitLab or Codeberg.

---

## v26.12.1

### Security

- Updates: the auto-updater now refuses to install an update without a SHA-256 hash, the Windows `curl.exe` fallback keeps certificate revocation checks (`--ssl-revoke-best-effort`), and download and redirect URLs are restricted to known mirror and CDN hosts over HTTPS.

---

## v26.12.0

### Added

- Updates: GitHub (`sambukuper/nztool_oar`) is now a third update mirror, alongside GitLab and Codeberg. It can be picked manually in Settings (Mirror: GitHub), and Auto mode now checks all three mirrors and installs from the one with the newest release, with GitLab still winning ties, then Codeberg, then GitHub.

---

## v26.11.2

### Added

- Themes: a permanent **From Background** entry, listed right after Default. It derives its colors from the current background image (downscaled to 64px, dominant colors via median cut): the most saturated dominant color becomes the accent, the darkest one the background and its surfaces, the lightest one the text. Saturation and lightness are clamped into the range of the built-in themes and a WCAG contrast guardrail keeps text readable; near-monochrome pictures fall back to neutral grays and keep their hue on the accent. The palette is stored in the config, so it survives restarts without decoding the picture again. Without a background image the entry stays visible but disabled.

---

## v26.11.1

### Fixed

- Timer: the speedrun timer is now one game-state machine instead of cursor guesses. It starts when the heist's own clock appears, is not stopped or reset by the pause menu, resets on Restart Heist (the clock restarts), and finishes with the target result and a sound on the win screen.
- Timer: quitting to the main menu mid-run freezes the time with no result and no sound, instead of letting the timer run on.

### Changed

- Timer: cursor-only start/stop detection is removed. Start, pause, restart, finish and abort are read from the game: the heist clock on the robber truck and the pause, win and main-menu widgets.
- Timer: the overlay and in-app timer show the game's own heist clock while it is readable, and fall back to wall time (with a warning in the log) if the clock never appears or stops moving.
- Timer: the existing log now carries a once-per-second diagnostic line with the level name, clock value and every widget flag, so a single session answers what the game was doing.

---

## v26.11.0

### Added

- Presets: portable one-line sharing codes under Options. Copy the selected preset as an `NZCFG1:` code that includes its original name, send it, and Apply it on another machine to add it as a new preset under that name without changing current settings. Name collisions get a `(2)`, `(3)`, ... suffix.
- Updates: new "Auto" mirror mode that checks GitLab and Codeberg, compares their versions numerically, and installs from the mirror with the newest release. It falls back automatically when one mirror is down and shows a clear error when neither is reachable.
- Updates: existing users are migrated to Auto once when upgrading to v26.11.0; manual mirror selections made afterwards are preserved.

### Changed

- Patch OAR: replaced the built-in installer/repair flow with a button that opens the external Classic Maps patcher page on GitLab.
- Performance: reduced minimized idle CPU usage from about 18% to under 1%.

### Removed

- Updates: GitFlic mirror support was removed; configs that still select GitFlic are migrated to Auto.

---

## v26.10.4

### Added

- Patch OAR: new block under In-Game HUD Overlay that installs, repairs, or removes the Classic Maps mod (kills the game process first, downloads the package from GitLab).
- UI: crisp resolution-independent vector Lucide icons across navigation tabs, buttons, and status controls.

### Fixed

- Timer: fixed layout overlap bug where Target Time entries overlapped the section label on dense columns.
- Timer: dynamic width calculation for timer action buttons and Patch OAR buttons to prevent edge clipping.
- UI: removed redundant subheader in Options card and restored clean section headers.

---

## v26.10.3

### Fixed

- Timer: end-screen detection now skips class default objects (e.g. Default__WinUI_C) so "Heist successful!" reliably stops the timer.
- Timer: restored getaway-van timer freeze detection with a stale-offset guard; the timer stops at the exact moment the in-game timer freezes.
- Timer: pause menu (ESC) no longer stops the timer; escaping into the van no longer resets it mid-run.
- Timer: edge-triggered finish with a 1.5s minimum run time guards against stale end-screen widgets from previous heists.

---

## v26.10.1

### Fixed

- UI: fixed dark/black markdown heading text colors in update dialog window to match active high-contrast theme.

---

## v26.10.0

### Changed

- Versioning: transitioned to CalVer (YY.MM.PATCH) versioning format starting with October 2026 release.

---

## v3.13.2

### Improved

- Macros: reduced default Save Item step delay from 150ms to 25ms to make inventory stashing fast and responsive for competitive speedruns.

---

## v3.13.1

### Added

- Mirror selector: runtime mirror switching in Settings (GitLab, GitFlic, Codeberg) without needing separate builds.
- Dynamic footer branding: "from <Mirror>" automatically displays the currently selected mirror with direct links.

### Changed

- Build system: unified into a single universal binary build instead of multi-channel compile-time artifacts.

---

## v3.13.0

### Added

- Speedrun Modifiers: added Rodman 20k Flasks modifier to lock pink beaker prices to $20,000 on Science Lab for competitive speedruns.

### Improved

- Memory: updated GWorld and GNames candidate offsets for latest game builds with automatic fallback.

---

## v3.12.1

### Fixed

- Input: fixed numeric input validation and bounds handling for Gangsta Grip digit setting.
- Localization: cleaned up and standardized English labels across advanced settings cards.

---

## v3.12.0

### Added

- Presets: overhauled preset management with separate selection and dedicated Load, Save, and Delete controls.
- Hacking Device: added `RMB + Esc mtd` macro that opens keypad with RMB and solves it via Esc method.

### Fixed

- Timer: prevented timer from auto-starting when `Auto Timer (Memory)` is disabled and ensured proper initialization on startup.
- UI: fixed timer time display font by unifying monospace typography with Inter font.

---

## v3.11.0

### Added

- Timer: dedicated Timer tab (⏱) with live speedrun timer and automatic Personal Best tracker.
- In-Game HUD Overlay: direct click-through topmost HUD rendered above OAR window with zero flicker (double-buffered Win32 layered window).
- Audio: fully embedded portable hitsounds (XP gain / hitsound) played directly from memory without external dependencies.
- Target Time: precise minutes, seconds, and 3-digit milliseconds configuration with leading zeroes.
- UI: About card with speedrun retime policy notice, and memory diagnostics relocated to Developer Tools.

---

## v3.10.9

### Added

- Misc: added OPEN OBS button with automatic detection across Registry, Steam libraries, and system drives.

### UI

- Navigation: relocated CHECK UPDATES button from Misc card to Settings tab under a dedicated Updates card.

---

## v3.10.8

### UI

- Fonts: embedded official Google Font Inter for clean, modern interface typography across all controls and text.

---

## v3.10.7

### Fixes

- Auto-update: launch background curl process silently with CREATE_NO_WINDOW to eliminate console cmd window on startup.

---

## v3.10.6

### Added

- Auto-update: full support for GitFlic distribution channel with automatic download of standalone .exe, real-time download progress, and SHA-256 verification.

---

## v3.10.5

### UI

- Title bar controls: unified minimize, maximize/restore, and close button icons to exact 10px vector geometry so the close cross is properly proportioned.

---

## v3.10.4

### Fixes

- UI: fixed overlapping text under buttons in Presets card by using dedicated aligned rows for preset actions and input fields.

---

## v3.10.3

### Added

- Presets: added Overwrite button to quickly update the currently selected preset with current settings without re-entering the preset name.

---

## v3.10.2

### Fixes

- Auto-Update: resolved UI thread deadlock when initiating download from update modal.
- Verification: support fetching standalone .sha256 release assets automatically.

---

## v3.10.1

### UI

- Section card accent line now dynamically matches the exact width of the title text instead of being fixed at 70px.

---

## v3.10.0

### Added

- In-App Auto-Update: download and install new releases directly inside the application with progress display and automatic restart.
- Cryptographic verification: release binaries are verified with SHA-256 before installation.
- Safe atomic binary replacement on Windows: old binary is renamed and cleaned up on subsequent launch.

### Fix

- Keep Item Clicker: reverted to v2.5.0-style continuous re-pressing (DOWN every iteration) instead of timer-gated presses: items are now reliably grabbed while sprinting. Default interval 5ms (200/sec), configurable via Keep Item Re-press slider (2-500ms). Old configs with 50ms are automatically migrated to the new default.

---

## v3.9.0

### Performance & Optimizations

- Instant startup: background images and animated GIFs now decode asynchronously in a dedicated worker thread, eliminating any startup lag or freezing.
- Streaming GIF decoder: frames are decoded and scaled on the fly, eliminating the multi-gigabyte memory spike on launch (99% lower peak RAM).
- Reduced memory footprint: GIF frames normalized to ~30 FPS and scaled to window dimensions, reducing persistent memory from 500+ MB to 20-60 MB.
- Zero-copy texture streaming: GPU texture updates now use reference counting (`Arc<ColorImage>`), eliminating 60-120 MB/s heap allocations during playback.

### Fix

- Keep Item Clicker: reduced re-press loop from 10ms poll / 50ms default interval to 2ms poll / 10ms default: items are now reliably grabbed while sprinting (regression from v3.7.1).
- Keep Item Re-press slider minimum lowered from 10ms to 2ms.

---

## v3.8.0

### Added

- Animated GIF backgrounds: pick a .gif in Theme → Image and it plays behind the cards (frame delays honored, repaint scheduled per frame; GIFs downscaled to 960x540 and capped at 240 frames).
- GIF pauses while the window is minimized or unfocused; "Always animate" toggle keeps it playing.
- Theme card shows "GIF WxH · N frames" for animated backgrounds.

---

## v3.7.3

### Fix

- OPEN OAR button now launches the game via ShellExecuteW (spawning explorer.exe with the steam:// link silently failed)

---

## v3.7.2

### Fix

- Update dialog Open release button now opens the page in the default browser via ShellExecuteW (spawning explorer.exe silently failed on some URLs)
- GitFlic build update button opens the GitFlic project releases page; GitLab build opens the GitLab release page (channel-aware)

---

## v3.7.1

### Fix

- Keep Item Clicker grabs items while sprinting again: the hold now re-presses (DOWN edge, never UP so nothing drops) every 50ms instead of a single assertion, so running over an item with Shift held picks it up. The 1000/sec SendInput flood stays gone (20 presses/sec default)
- New Advanced option Keep Item Re-press (10-500ms, default 50): lower it if grabs still miss at high speed

---

## v3.7.0

### Added

- New theme presets: Ubuntu, Mint, Fedora, Debian, Arch, plus light themes Paper, Snow, Sage (38 presets total)
- Theme dropdown is now sorted alphabetically (Default first, Custom last)
- Background picture: set a custom .png/.jpg wallpaper behind the cards with adjustable opacity (Theme card → Background Picture)
- Card opacity slider: make the blocks semi-transparent to reveal the wallpaper (Theme card → Cards)
- New macro Save Item (one-shot): while LMB is held, on bind press sends Esc, releases the held buttons synthetically while the menu is open (this is what stashes the item instead of dropping it), then sends Esc again. A physically held finger is protected by a one-shot hook guard that swallows the release; default step delay 150ms for menu timing

### Fix

- Centered the sidebar footer rows (version / from / by) as single units

---

## v3.6.1

### Fix

- Auto Clicker with 0ms delay no longer busy-spins (`yield_now` -> 1ms floor): fixes 100% load on one core and the SendInput flood that lagged the whole PC
- Keep Item Clicker no longer sends mouse-hold `SendInput(DOWN)` every 1ms (1000/sec); hold is asserted once plus a 100ms keep-alive, fixing CPU/input-queue overload while keeping the hold active

---

## v3.5.1

### Fix

- Update checking now uses GitLab Releases after the project migration
- Public release and author links now point to GitLab

---

## v3.5.0

### Security

- Updates now open the official release page instead of replacing the running executable from release assets
- Use absolute Windows system paths for OAR controls and opening the log directory
- Clamp loaded macro settings to the ranges exposed by the UI

### Reliability

- Side mouse button hooks now dispatch through a bounded queue, preventing hook delays and thread bursts
- Add explicit type annotations to the window-procedure pointer conversion

---

## v3.4.7

### Fix

- Window resize now uses native Windows hit-testing (`WM_NCHITTEST`) instead of egui `BeginResize` on mouse release

---

## v3.4.6

### Fix

- Fixed window resize with custom title bar: thin edge zones (8px) that do not block UI clicks

---

## v3.4.5

### Fix

- Fixed broken UI input in v3.4.4 (resize overlay blocked all clicks and drags)

---

## v3.4.4

### UI

- Fixed window resize with custom title bar (drag edges and corners to resize)
- Minimum window size lowered to 560x460

---

## v3.4.3

### Themes

- Added **Kanagawa Wave** (dark blue accents, warm text)
- Added **Kanagawa Dragon** (dark red/gold palette)
- Added **Rose Pine** (Rosé Pine inspired)
- Added **Midnight Frost** (cold dark UI with icy blue accent)
- Added **Night Owl** (classic Night Owl palette)
- Added **Iceberg** (cool gray-blue tones)
- Renamed **Tsar** to **Czar** (old config values still load)
- **Catppuccin** now shown as **Catppuccin Mocha** in the theme list

Total: **29 presets** + Custom.

### Docs

- Added Russian README (`README.ru.md`)

---

## v3.4.2

### UI

- Custom themed title bar replaces native Windows decorations
- Window drag, minimize, maximize, close on the custom bar
- Double-click title area toggles maximize

---

## v3.4.1

### Themes

- Added 10 editor themes: Dracula, Monokai, Catppuccin, Tokyo Night, One Dark, Solarized, GitHub Dark, Synthwave, Material, Everforest

---

## v3.4.0

### Themes

- Added Tsar, Nord, Sakura, Forest, Midnight, Rose, Sunset, Ocean

---

## v3.3.1

### Settings

- Moved **Allow Duplicate Binds** checkbox to Advanced > Monitor & Window

---

## v3.3.0

### Features

- **Allow Duplicate Binds**: multiple macros can share the same key (off by default)
