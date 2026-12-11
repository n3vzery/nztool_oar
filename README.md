[![Download nztool_oar.exe](https://img.shields.io/badge/Download-nztool__oar.exe-brightgreen?style=for-the-badge&logo=windows)](https://gitlab.com/n3vzery/nztool_oar/-/releases/permalink/latest/downloads/nztool_oar.exe)

# nztool oar

[Русский](README.ru.md)

A small tool I wrote for myself for [One-armed Robber](https://store.steampowered.com/app/2551020/Onearmed_robber/): hotkeys, clickers and a speedrun timer. Rust + egui, works through WinAPI, no DLL injection. Windows x64 only.

Current version: [![Latest release](https://gitlab.com/n3vzery/nztool_oar/-/badges/release.svg)](https://gitlab.com/n3vzery/nztool_oar/-/releases)

<img width="680" height="560" alt="image" src="https://github.com/user-attachments/assets/243a74ab-ce43-4fb8-b8b5-12ca7900f3c8" />

## Download and run

Download `nztool_oar.exe` from [Releases](https://gitlab.com/n3vzery/nztool_oar/-/releases) (GitLab, Codeberg or GitHub, same file on all three). No installer, no admin rights, just run it.

Start the game, start the tool, click **bind** next to a macro, press a key, turn the toggle on. Macros only fire while the game window is focused, so nothing leaks into Discord or your browser.

## What's inside

- **Hacking Device** - centers the cursor, clicks through the minigame, finishes with a click, a jump or a double Esc. If the cursor lands off-center on your setup, adjust the Y offset in Settings.
- **Speedrun timer** - follows the game's own heist clock. It starts when the heist's timer appears, freezes (without stopping) while the pause menu is open, resets on Restart Heist, finishes with the target result and a sound on the win screen, and freezes without a result if you quit to the main menu mid-run. There is a transparent click-through overlay if you want the timer over the game.
- **Clickers** - auto clicker (holds while you hold LMB), double click, save item, keep item, fast loadout, gangsta grip.
- **Movement** - bhop, shift toggle, no fall damage.
- **Buttons for lazy people** - kill OAR if it hangs, open OAR, open OBS.
- **Patch OAR** - the Classic Maps mod moved to a separate project, [nzbuild_oar](https://gitlab.com/n3vzery/nzbuild_oar). The button in the tool just opens that page.

## Presets

Configs are saved as presets in `%APPDATA%\nzconfig\presets\`. You can also share a preset as a text code: select a preset, press **Copy code**, send the `NZCFG1:...` string to a friend. On his side he pastes it into the import field and presses **Apply**, it appears in his list under the same name. His current settings are not touched.

## Other stuff

- 39 color themes plus a custom one, background image or GIF if you want it pretty. **From Background** builds a readable theme from the wallpaper itself: it takes the dominant colors of the picture and keeps the contrast intact.
- Updates: the **CHECK UPDATES** button looks at GitLab, Codeberg and GitHub and takes the newer version (Auto mode). You can also pin one mirror in Settings.
- Config: `%APPDATA%\nzconfig\config.json`, log: `%APPDATA%\nzconfig\nztool.log`. If something breaks, the log is the first place to look.

## Building from source

You need Rust 1.85+ (`x86_64-pc-windows-msvc`), Visual Studio Build Tools with the C++ workload, and the Windows SDK.

```powershell
git clone https://gitlab.com/n3vzery/nztool_oar.git
cd nztool_oar
cargo build --release
```

The exe lands in `target\release\nztool_oar.exe`.

## Donations

- **Solana**: `CyAcEFouumgnAqm4Z24frQVgwuRDapLK3FnMtVPRLYKN`
- **Ethereum**: `0x064532f115223298bd34551cea3b5563c101a115`
- **Bitcoin (SegWit)**: `bc1ql8k70eavvyllcxafxq6jvsgf47zepzl7d3qegu`
- **Bitcoin (Taproot)**: `bc1pdqzfvxfwwrsn63c96dqzcxsekmufe52hrwgskwxmm64uep7mphuqmafdel`

## License

AGPL-3.0, see [LICENSE](LICENSE).

Author: [nevzery](https://gitlab.com/n3vzery)
