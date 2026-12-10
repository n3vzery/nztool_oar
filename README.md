# nztool oar

[Русский](README.ru.md)

**Macro utility for [One-armed Robber](https://store.steampowered.com/app/2551020/Onearmed_robber/) (OAR).** Hotkeys and automations with a graphical UI. Windows only.

Current version: **3.5.1**

<img width="681" height="569" alt="image" src="https://github.com/user-attachments/assets/77fd152c-1e44-4f09-b4bd-4900f1108774" />


> [!TIP]
>
> ### [🎉 Support me](./Funding.md)
>
> **Solana**: `CyAcEFouumgnAqm4Z24frQVgwuRDapLK3FnMtVPRLYKN`  
> **Ethereum**: `0x064532f115223298bd34551cea3b5563c101a115`  
> **Bitcoin (SegWit)**: `bc1ql8k70eavvyllcxafxq6jvsgf47zepzl7d3qegu`  
> **Bitcoin (Taproot)**: `bc1pdqzfvxfwwrsn63c96dqzcxsekmufe52hrwgskwxmm64uep7mphuqmafdel`  

>


---

## What it does

nztool oar is a Rust desktop app with an egui UI. It:

- listens for assigned keys and mouse buttons;
- runs macros **only when `OAR-Win64-Shipping.exe` is focused** (if *Only OAR Window* is enabled);
- saves settings to `%APPDATA%\nzconfig\`;
- checks for updates on [GitHub Releases](https://github.com/n3vzery/nztool_oar/releases).

---

## Quick start

### Download a prebuilt binary

1. Open [Releases](https://github.com/n3vzery/nztool_oar/releases/latest).
2. Download `nztool_oar.exe`.
3. Run as a normal user (admin rights are not required).
4. On first launch, the app creates a config at `%APPDATA%\nzconfig\config.json`.

### Minimal setup before playing

1. Launch OAR and set your resolution / monitor.
2. In nztool oar, open the **Advanced** tab (⚙) → **Monitor & Window**:
   - **Monitor ID**: the monitor where the game runs (`1` = first monitor).
   - Adjust **Y Offset** for macros if needed (see **Features** below).
3. On the **Main** tab (🏠), for each feature you need:
   - click **bind** and assign a key or mouse button;
   - turn on the toggle on the right.
4. Make sure **Only OAR Window** is enabled so macros do not fire in other apps.

> **Note:** a feature only stays enabled if it has a bind assigned. Without a bind, the toggle turns off automatically.

---

## Interface

| Tab | Purpose |
|-----|---------|
| **Main** (🏠) | All macros, presets, KILL/OPEN OAR buttons, update check |
| **Advanced** (⚙) | Monitor, coordinates, timings, theme, fine-tuning |

### Assigning a bind

1. Click **bind** on a feature. The field shows `...`.
2. Press a key or mouse button:
   - keyboard: `A`-`Z`, `0`-`9`, `F1`-`F12`, `Space`, `Esc`, arrows, and more;
   - mouse: **Middle**, **Mouse 4**, **Mouse 5**.
3. Press `Esc` while assigning to cancel.
4. The **×** button clears the bind and disables the feature.

### Macro types

| Type | Behavior |
|------|----------|
| **One-shot** | Press bind once, macro runs once |
| **Toggle** | Press bind to turn on/off; stays active until toggled off |

---

## All features

### Hacking Device

Three variants of the same macro: the cursor moves to screen center plus a Y offset, a burst of `PostMessage` clicks is sent, then a final action runs.

| Feature | What it does |
|---------|--------------|
| **Click mtd** | After hacking: move cursor back and send a normal LMB click |
| **Jump mtd** | After hacking: press **Space** (jump) |
| **Esc mtd** | After hacking: double-tap **Esc** |

Settings: **Advanced** → *Hacking Device Offsets* (Click / Jump / Esc Y Offset) and *Hacking Timing* (delay, PostMessage count, Esc double-tap delay).

---

### Menu / Navigation

| Feature | What it does |
|---------|--------------|
| **Tips Skip** | Moves the mouse to the tips-skip button and clicks |
| **Restart** | `Esc`, pause, click the restart button |
| **Quick Exit** | `Esc`, then two clicks at configured coordinates (fast exit from game/menu) |

Settings: *Menu & Navigation Offsets* (Tips Skip Y, Restart Y) and *Navigation Timing & Coordinates* (delays, Quick Exit coordinates, Block Input).

---

### Clicking & Item Macros

| Feature | Type | What it does |
|---------|------|--------------|
| **Auto Clicker** | Toggle | While LMB is held, spams clicks or a selected key at a set delay |
| **Double Click** | One-shot | Sends a double (or N-click) LMB/RMB burst |
| **Keep Item Clicker** | Toggle | Holds LMB or RMB while the mode is active |
| **Hold Item Bug** | One-shot | Hold LMB → `Esc` → release → `Esc` (hold-item bug) |
| **Fast Loadout** | One-shot | Mouse wheel scroll + click (fast loadout swap) |
| **Gangsta Grip** | One-shot | Hold LMB → `Esc` → slot digit (1-3) → `Esc` |

Settings: **Advanced** → *Spam & Click Macros*: Auto Clicker mode (Mouse/Keyboard), delay, click method (SendInput / PostMessage), Double Click and Keep Item buttons, Gangsta Grip digit.

**Auto Clicker details:**
- **Mouse**: clicks via SendInput or PostMessage (PostMessage supports clicks per tick).
- **Keyboard**: spams a chosen key (`E`, `F`, `Space`, `Q`, `R`, `C`, `V`, `G`, `Tab`).
- Activated by bind; runs while LMB is held and the mode is on.

---

### Movement

| Feature | Type | What it does |
|---------|------|--------------|
| **Bhop** | Toggle | While Space is held, rapidly taps Space (bunny hop) |
| **No Fall Damage** | One-shot | Double-tap `Esc` with a configurable delay |
| **Shift Toggle** | One-shot / on Shift | Toggles Shift held/released. Best bound to Shift |

Settings: *Movement*: Bhop Tap Interval, No Fall Damage Delay.

---

### System

| Feature | Type | What it does |
|---------|------|--------------|
| **Toggle All Macros** | Toggle | Temporarily disables **all** macros. Shows `ALL MACROS DISABLED` in red on the Main tab |

---

## Extra features

### Presets

On **Main** → **Options** card:
- **Select Preset**: load a saved settings profile;
- **New Preset Name** + **Create**: save current settings;
- **Delete**: remove the selected preset.

Preset files: `%APPDATA%\nzconfig\presets\*.json`

### Themes

**Advanced** → **Theme** card: 29 presets including Default, Lime, Gruvbox, Amber, Ice, Czar, Nord, Sakura, Forest, Midnight, Rose, Sunset, Ocean, Dracula, Monokai, Catppuccin Mocha, Tokyo Night, One Dark, Solarized, GitHub Dark, Synthwave, Material, Everforest, Kanagawa Wave, Kanagawa Dragon, Rose Pine, Midnight Frost, Night Owl, Iceberg, or Custom (your own colors).

### Misc (Main tab)

| Button / option | Description |
|-----------------|-------------|
| **KILL OAR** | Force-kills `OAR-Win64-Shipping.exe` |
| **OPEN OAR** | Launches the game via Steam (`steam://launch/2551020`) |
| **CHECK UPDATES** | Checks GitHub for a new release |
| **Only OAR Window** | Macros only run when OAR is focused |
| **System Timing** | Polling Interval and Focus Cache TTL (advanced) |

**Advanced** tab → **Monitor & Window**:

| Option | Description |
|--------|-------------|
| **Allow Duplicate Binds** | Off by default. When enabled, multiple macros can share the same key and all bound macros fire on press |

### Auto-update

On startup, the app checks the latest GitHub release. If a newer version exists, it offers to download `nztool_oar.exe` with SHA256 verification.

### Developer mode

In **Advanced** → *Gangsta Grip Digit*, enter `6969` to unlock **Developer Tools**:
- **Enable Click Debugging**: log click coordinates to a console;
- **Open Log Directory**: open `%APPDATA%\nzconfig\`.

---

## Files and paths

| Path | Contents |
|------|----------|
| `%APPDATA%\nzconfig\config.json` | Main config |
| `%APPDATA%\nzconfig\presets\` | Presets |
| `%APPDATA%\nzconfig\nztool.log` | App log |

**Save / Load / Default** buttons in Advanced save, load, and reset the config.

---

## Building from source

The project builds **only on Windows x64**. Linux and macOS are not supported (`windows`, `rdev`, WinAPI hooks).

### 1. Install tools

| Component | Why |
|-----------|-----|
| [Rust](https://rustup.rs/) **1.85+** | `Cargo.toml` uses `edition = "2024"` |
| **Visual Studio Build Tools** with *Desktop development with C++* | Links `x86_64-pc-windows-msvc` |
| **Windows 10/11 SDK** | `rc.exe` for icon and manifest (`build.rs`) |

Install Rust (PowerShell):

```powershell
winget install Rustlang.Rustup
rustup default stable
rustup target add x86_64-pc-windows-msvc
```

After installing VS Build Tools, restart your terminal and verify:

```powershell
rustc --version
cargo --version
```

### 2. Clone the repo

```powershell
git clone https://github.com/n3vzery/nztool_oar.git
cd nztool_oar
```

### 3. Build

**Standard release build:**

```powershell
cargo build --release
```

Output: `target\release\nztool_oar.exe`

**Release build with SHA256 (for GitHub Releases):**

```powershell
.\build_release.ps1
```

The script:
1. reads the version from `Cargo.toml`;
2. runs `cargo build --release`;
3. computes SHA256;
4. copies `nztool_oar.exe` and `nztool_oar.exe.sha256` to `dist\`.

**Automated GitHub Release (recommended):**

Pushing a version tag to [nztool_oar](https://github.com/n3vzery/nztool_oar) triggers [GitHub Actions](.github/workflows/release.yml). The workflow builds the release binary, writes `nztool_oar.exe.sha256` (64 lowercase hex chars, no trailing newline), and attaches both files to the GitHub Release. Auto-update requires both assets.

```powershell
# 1. Bump version in Cargo.toml, commit, push main to both remotes
git push origin main
git push prod main

# 2. Tag and push to prod (public releases repo)
git tag v3.4.3
git push prod v3.4.3
```

The tag must match `Cargo.toml` (e.g. tag `v3.4.3` → `version = "3.4.3"`).

### 4. Run the built binary

```powershell
.\target\release\nztool_oar.exe
```

### Project layout

```
nztool_oar/
├── Cargo.toml          # deps and version
├── build.rs            # compiles app.rc (icon, manifest)
├── build_release.ps1   # local release + SHA256 + dist/
├── .github/workflows/  # CI: tag push -> release build on Windows
├── src/
│   ├── main.rs         # entry point, egui window
│   ├── ui.rs           # UI
│   ├── hooks.rs        # global keyboard/mouse hooks
│   ├── worker.rs       # macro logic
│   ├── state.rs        # config, presets, OAR focus
│   ├── features.rs     # feature IDs and binds
│   ├── update.rs       # GitHub auto-update
│   └── utils.rs        # logging
└── .cargo/config.toml  # linker: rust-lld (faster linking)
```

### Common build issues

| Problem | Fix |
|---------|-----|
| `linker not found` / `LINK : fatal error` | Install VS Build Tools with C++ and Windows SDK |
| `rc.exe not found` | Install Windows SDK; `build.rs` searches standard paths |
| Error about `edition 2024` | Update Rust: `rustup update stable` |
| Antivirus blocks the exe | Add `target\` or `dist\` to exclusions (false positive on macros/hooks) |

### Debug build

```powershell
cargo build
```

Output: `target\debug\nztool_oar.exe` (no strip, larger file).

---

## Support the project

If you find this tool useful, you can [support the author](https://app.lava.top/n3vzery?tabId=donate).

---

## License

Released under [GNU GPL v3](LICENSE).

---

## Author

[n3vzery](https://github.com/n3vzery)
