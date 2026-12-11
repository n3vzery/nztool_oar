# Tooling

How the evidence in `raw/` was produced. Everything here is read-only against the
game install; no game file is modified.

## Versions used

- `repak` (pak reader, already installed at `C:\\Users\\nzboost\\.cargo\\bin\\repak.exe`).
- `universal-modder` installed with `uv tool install git+https://github.com/rehan-remade/universal-modder`
  (gives the `um` CLI; `um scan <game>` fingerprints engine, runtime, anti-cheat,
  loaders and save folder). The underlying engine scanner is
  `game-scanner` (https://github.com/rehan-remade/game-scanner); its git history
  records UE 5.0-5.5 plus a `UE4.27-5.1` range and treated UE 4.26/4.27 as
  ambiguous.
- REA (Runtime Engine Analyzer) downloaded from
  https://github.com/Vilsol/RuntimeEngineAnalyzer/releases/tag/v0.1.0
  (`runtime-engine-analyzer-win-x64.exe`, run from `C:\\Users\\nzboost\\Downloads\\REA\\`).
- Python 3.12 for small throwaway scripts.
- The running game process `OAR-Win64-Shipping.exe` (Steam), read from its own
  memory by small PowerShell/C# snippets (read-only).

## What was run, in order

1. **Pak inventory.** `repak list OAR-WindowsNoEditor.pak` produced
   `raw/2026-11-27-pak-inventory.md` (counts by path prefix and top-level map
   directories).
2. **Global scan.** `um scan "C:\\Program Files (x86)\\Steam\\steamapps\\common\\One-armed robber"`
   produced `raw/2026-11-27-universal-modder-scan.txt`. It identified a
   non-IoStore pak, UE 4.26-4.27 in content, and an encrypted config; anti-cheat
   and loaders were not detected.
3. **REA attachment.** REA was started, the game was launched, and REA attached
   once the window appeared. The readout (UE 4.27, no Object Store) was captured
   as `raw/2026-11-27-rea.txt`.
4. **Live memory read** of the running game (read-only). A short PowerShell/C#
   script read the game module base, resolved the `GWorld` chain that produced
   stable values across the main menu and several maps, and dumped the
   level/world name strings visible near those pointers. Recorded in
   `raw/2026-11-27-live-memory.md`. The `FName` pool was found but read-back was
   not decoded from that run, so the timer still carries the old static offsets as
   an unproven fallback.
5. **Automated game interactions** (read-only observation). A Python script drove
   the game with `pydirectinput`/Win32 input to click through the menus into
   jewellery store and into the loading transition, reading the same memory each
   second. Recorded in `raw/2026-11-27-live-interactions.md`.

## Running the scans again

From the repo root, against the default Steam install:

```powershell
# pak listing
repak list "C:\\Program Files (x86)\\Steam\\steamapps\\common\\One-armed robber\\OAR\\Content\\Paks\\OAR-WindowsNoEditor.pak"

# global fingerprint
um scan "C:\\Program Files (x86)\\Steam\\steamapps\\common\\One-armed robber"
```

REA is interactive: launch REA, start the game, attach to `OAR-Win64-Shipping.exe`,
copy the readout. The live-memory and interaction captures are throwaway scripts
that pointed at a running process; they are not checked in, only their text output
under `raw/` is.

## Lua dumper / live UE object inspection (current inspection workflow for map/level name)

This describes the **current way used in practice to inspect/read level (map) names live** via a Lua-capable in-process dumper/inspector workflow (referred to here as "Lua dumper"). It is an inspection/verification method (not the Rust tool's memory reader). **Note (2026-06-09):** in this workspace/session the concrete "other tool" Lua dumper script files were not located by search (no `.lua` dumper files found under the repo/workspace common dirs searched); the workflow below is documented from (a) the in-repo Rust implementation in `src/timer.rs` (`map_name`, `normalize_map_name`, `is_real_map_name`) and (b) established UE4.27 + in-memory layout facts recorded in `knowledge/memory-signals.md` and `knowledge/raw/2026-11-27-name-pool-acceptance.md`. Treat any tool-specific Lua API names as illustrative unless confirmed by the actual dumper you run.

**Goal.** Read the current world/map identifier the same way the tool reasons about it: resolve a "real" map name, else treat as transitional/unavailable (`TRANSITIONAL` in the tool).

**Key addresses/layout (this build, proven/unproven as noted in memory-signals.md):**
- Game module base observed in 2026-11-27 captures: `0x7FF710830000` (re-check after updates).
- `GWorld`: `base + 0x4C4FE30` (FOUND in tool codepath context; validate in-game). See `memory-signals.md`.
- FName pool: `base + 0x4ACC140` with `Blocks[]` at `pool+0x10`; entry encoding `[u16 header][bytes][pad2]`, `len = header >> 6`, `bIsWide = header & 1`, id `= (block<<16)|(byteOffset>>1)`. Verified in `knowledge/raw/2026-11-27-name-pool-acceptance.md` (index 0 is `None`).

**Resolution order (matches `src/timer.rs::map_name`, windows path):**
1. If `GWorld` is null/unreadable (`<= 0x10000`) → treat as `TRANSITIONAL` (no real map).
2. Read `ULevel* level = *(GWorld + 0x30)` (PersistentLevel). If valid, read `FName` id at `level + 0x18`; resolve to string via FName pool. If the resolved string is a **real** map name, use it.
3. If not real, try outer: `UObject* outer = *(level + 0x20)`; read `FName` id at `outer + 0x18`, resolve, if real use it.
4. If still not real, fallback: read `u32` at `GWorld + 0x18` as an FName id and resolve via pool; if real use it.
5. **Normalize** (`normalize_map_name`): if the string contains `/`, take the substring after the last `/`; then trim. **Real map name test** (`is_real_map_name`): non-empty, not `"None"`, not `"PersistentLevel"`. If the result is not real → `TRANSITIONAL`.

**Related ways to resolve / cross-check (same logical level name):**
- The tool also scans GUObjectArray tail for widget class name instances (e.g. `WinUI_C`, `MainMenuUI`, `PauseMenu`, loading/fade widgets) to infer UI state; this does **not** replace the world/level map name but is related context in `memory-signals.md` (UI widget counts). Map name comes from the world/level FName chain above.
- Historical note: older autosplitter/static chains were disproved for this build (see `failed-approaches.md`, `memory-signals.md` “Live status (2026-11-27)”). Do not reuse dead offsets.

**How to perform this via a Lua dumper (conceptual UE4SS-style workflow):**
- Launch `OAR-Win64-Shipping.exe`. Load/attach your Lua-capable dumper/UE4SS instance according to that tool’s instructions (out of scope here).
- In Lua, obtain the world object if the API exposes it (e.g. patterns like `FindFirstOf("World")`, engine world accessors), **or** if the tool allows raw memory reads use the addresses above (module base + RVAs). The mapping is: UWorld at GWorld address; PersistentLevel at `GWorld+0x30`; ULevel UObject name FName at `+0x18`, Outer UObject* at `+0x20`, Outer name FName at outer`+0x18`; optional world-name FName id fallback at `GWorld+0x18`.
- Resolve FName ids using the game’s FName pool layout above (or the dumper’s built-in FName resolver if equivalent). Confirm against `raw/2026-11-27-name-pool-acceptance.md` examples (e.g. known names like `RobberTruck_C`, `MainMenuUI`, `WinUI_C` appear in the pool).
- Apply the same normalization and “real name” rules as above; if nothing real resolves, report `TRANSITIONAL` (loading/menu transition states often show this in the in-tool reader).
- Record findings in `knowledge/raw/` (with timestamps, game/build notes) and update `memory-signals.md` / this page if offsets or behavior change. User in-game observations remain ground truth per repo rules.

## Notes

- Reading another process's memory is read-only here. No code is injected and no game file is written (unless your external dumper tool writes dump files — treat those as evidence artifacts under `raw/` or documented locations).
- `universal-modder` currently mislabels some UE 4.27 content as 4.26 inside the pak scan; the REA readout and the exe string are the authoritative engine version.
- Dumps are observations of one machine at one time. If a game update lands, treat every captured offset and address as suspect until rechecked.
