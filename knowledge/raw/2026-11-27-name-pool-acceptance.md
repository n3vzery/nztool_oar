# Name-pool acceptance run: index 0 = `None`, real names in all four snapshots

Date: 2026-11-27. Offline, dumps only. Module base `0x7FF710830000` in all four.
Pool read at `base+0x4ACC140`, `Blocks[]` at `base+0x4ACC150`, entry
`[u16 header][bytes][pad2]`, `len = header >> 6`, `bIsWide = header & 1`,
id `= (block << 16) | (byteOffset >> 1)`.

Script: `%TEMP%\nztool_live\accept_pool.py <snapshot>`. Output verbatim:

```
=== menu2: CurrentBlock=39 cursor=0x330C names=58918
   index 0 -> 'None' (header 0x6F4E011E)
   RobberTruck      1  RobberTruck_C
   JewelleryStore   3  JewelleryStore, JewelleryStore_BuiltData, JewelleryStore_C
   MainMenu         3  MainMenu, MainMenuUI, MainMenuWidget
   WinUI            2  WinUI, WinUI_C
   LoadingImageUI   1  LoadingImageUI_C
   MainMenuUI       1  MainMenuUI
   PauseMenu        1  PauseMenu
   HUDUI            1  HUDUI
   WaitToLeaveUI    2  WaitToLeaveUI, WaitToLeaveUI_C
=== gameplay: CurrentBlock=39 cursor=0x330C names=58918
   index 0 -> 'None' (header 0x6F4E011E)
   RobberTruck      1  RobberTruck_C
   JewelleryStore   3  JewelleryStore, JewelleryStore_BuiltData, JewelleryStore_C
   MainMenu         3  MainMenu, MainMenuUI, MainMenuWidget
   WinUI            2  WinUI, WinUI_C
   LoadingImageUI   1  LoadingImageUI_C
   MainMenuUI       1  MainMenuUI
   PauseMenu        1  PauseMenu
   HUDUI            1  HUDUI
   WaitToLeaveUI    2  WaitToLeaveUI, WaitToLeaveUI_C
=== endheist: CurrentBlock=39 cursor=0x31CA names=58902
   index 0 -> 'None' (header 0x6F4E011E)
   RobberTruck      1  RobberTruck_C
   JewelleryStore   3  JewelleryStore, JewelleryStore_BuiltData, JewelleryStore_C
   MainMenu         3  MainMenu, MainMenuUI, MainMenuWidget
   WinUI            2  WinUI, WinUI_C
   LoadingImageUI   1  LoadingImageUI_C
   MainMenuUI       1  MainMenuUI
   PauseMenu        1  PauseMenu
   HUDUI            1  HUDUI
   WaitToLeaveUI    2  WaitToLeaveUI, WaitToLeaveUI_C
=== end2: CurrentBlock=39 cursor=0x330C names=58918
   index 0 -> 'None' (header 0x6F4E011E)
   RobberTruck      1  RobberTruck_C
   JewelleryStore   3  JewelleryStore, JewelleryStore_BuiltData, JewelleryStore_C
   MainMenu         3  MainMenu, MainMenuUI, MainMenuWidget
   WinUI            2  WinUI, WinUI_C
   LoadingImageUI   1  LoadingImageUI_C
   MainMenuUI       1  MainMenuUI
   PauseMenu        1  PauseMenu
   HUDUI            1  HUDUI
   WaitToLeaveUI    2  WaitToLeaveUI, WaitToLeaveUI_C
```

Raw bytes at `Blocks[0] + 0`:

```
1E 01 4E 6F 6E 65   header 0x011E, bytes "None"   (u32 at +0 = 0x6F4E011E)
```

The cursor difference between `endheist` (`0x31CA`, 58,902 names) and the other
three (`0x330C`, 58,918 names) is consistent with `endheist` being captured earlier
in the same session, before a few names were appended.

## Contradiction this run settles

`raw/2026-11-27-live-chain-validation.md` recorded that `RobberTruck`, `Menuload`,
`MainMenuUI_C` and `PauseMenu_C` were **absent** from the pool. That scan looked at
`base+0x04ACE890`, which is not the pool. At the real pool the names are present,
with the exact spellings the assets use: `RobberTruck_C`, `MainMenuUI`, `PauseMenu`
(there is no `Menuload` and no `MainMenuUI_C` name in the build; the widget class is
`MainMenuUI` and the widget class for the win screen is `WinUI_C`).
