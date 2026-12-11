# World role signals (host vs client) in the seven full-memory dumps

Date: 2026-11-28. Inputs: the seven full-memory dumps in
`C:\Users\nzboost\AppData\Local\Temp\nztool_live\dumps\` (`menu`, `menu2`,
`gameplay`, `endheist`, `end2`, `pause`, `pause2`), read through their
`.index.json` chunk maps with a throwaway reader (no product code involved).

Purpose: decide whether a readable host/client signal exists for a Discord Rich
Presence state line, before writing any code.

## Method

- `GWorld = u64(base + 0x4C4FE30)` (the proven global). `base` is the module
  base stored in each index file (e.g. `menu2`: `0x7FF710830000`).
- Object name = FName id at `obj + 0x18`, class = name at `[obj + 0x10] + 0x18`,
  both decoded through the FName pool at `base + 0x4ACC140`
  (`Blocks` at `+0x4ACC150`, id = `(block << 16) | (byteOffset >> 1)`).

## UWorld field map (menu2, a main-menu session)

| Offset | Value | Class | Name |
| --- | --- | --- | --- |
| 0x030 | pointer | `Level` | `PersistentLevel` |
| 0x038 | pointer | `SteamNetDriver` | `SteamNetDriver` |
| 0x040 | pointer | `LineBatchComponent` | `LineBatchComponent` |
| 0x048 | pointer | `LineBatchComponent` | `LineBatchComponent` |
| 0x050 | pointer | `LineBatchComponent` | `LineBatchComponent` |
| 0x058 | pointer | `GameNetworkManager` | `GameNetworkManager` |
| 0x060 | pointer | `PhysicsCollisionHandler` | `PhysicsCollisionHandler` |
| 0x0E8 | pointer | `ParticleEventManager` | `ParticleEventManager` |
| 0x0F0 | pointer | `DefaultPhysicsVolume` | `DefaultPhysicsVolume` |
| 0x110 | pointer | `NavigationSystemV1` | `NavigationSystemV1` |
| 0x118 | pointer | `MainMenuGM_C` | `MainMenuGM_C` |
| 0x120 | pointer | `GameStateBase` | `GameStateBase` |
| 0x128 | pointer | `AISystem` | `AISystem` |
| 0x130 | pointer | `AvoidanceManager` | `AvoidanceManager` |
| 0x148 | pointer | `SteamNetDriver` | (unnamed) |
| 0x180 | pointer | `RobberGI_C` | `RobberGI_C` |

The same probe in `gameplay` gives `0x118 = RobberGM_C`, `0x120 =
RobberGameState_C`, `0x180 = RobberGI_C`; `endheist` gives `0x118 =
RobberGM_Rain_C`. `0x118` is therefore the world's GameMode pointer
(`UWorld::AuthorityGameMode`) and `0x120` the GameState pointer, in every dump.

Note: a `SteamNetDriver` exists in **every** dump, main menu included, so
"a net driver exists" is **not** a multiplayer signal. The driver present in
the menu is not proof of a networked session.

## PlayerArray (GameState + 0x238)

Scanning the GameState object for TArray-shaped fields finds exactly one whose
elements are `PlayerState` objects: `GameState + 0x238` (`data`, `Num` at +8,
`Max` at +0xC).

| Dump | Captured | World | GameMode (`0x118`) | GameState (`0x120`) | PlayerArray |
| --- | --- | --- | --- | --- | --- |
| `menu` | 2026-11-27 21:08:18 | `MainMenu` | `MainMenuGM_C` | `GameStateBase` | `Num=1 Max=4`, first `PlayerState` |
| `menu2` | 2026-11-27 22:05:39 | `MainMenu` | `MainMenuGM_C` | `GameStateBase` | `Num=1 Max=4`, first `PlayerState` |
| `gameplay` | 2026-11-27 21:50:23 | `JewelleryStore` | `RobberGM_C` | `RobberGameState_C` | `Num=1 Max=4`, first `RobberPlayerState_C` |
| `endheist` | 2026-11-27 20:47:26 | `Map_Harbour` | `RobberGM_Rain_C` | `RobberGameState_C` | `Num=1 Max=4`, first `RobberPlayerState_C` |
| `end2` | 2026-11-27 21:55:09 | `JewelleryStore` | `RobberGM_C` | `RobberGameState_C` | `Num=1 Max=4`, first `RobberPlayerState_C` |
| `pause` | 2026-11-28 15:01:28 | `JewelleryStore` | `RobberGM_C` | `RobberGameState_C` | `Num=1 Max=4`, first `RobberPlayerState_C` |
| `pause2` | 2026-11-28 15:06:03 | `JewelleryStore` | `RobberGM_C` | `RobberGameState_C` | `Num=1 Max=4`, first `RobberPlayerState_C` |

`Max=4` in every dump, i.e. the array has been grown for a four-player lobby
even though it holds one entry while alone.

## Map name chain, re-checked per dump

`[GWorld + 0x30]` is the PersistentLevel object whose own name is
`PersistentLevel` (rejected by `is_real_map_name`), and its Outer (`level +
0x20`) is the World itself, whose name is the map: `MainMenu`, `JewelleryStore`,
`Map_Harbour`. So `map_name()` resolves `MainMenu` (menu), `JewelleryStore`
(heist/win screen/pause) and `Map_Harbour` (end of a Harbour heist) with the
shipped code path, and its `TRANSITIONAL` branch is the not-yet-captured case
(no dump was taken during a level load).

## What these dumps cannot answer

- No dump is a client session, so nothing here shows what a client-side world
  looks like.
- No dump has more than one `PlayerArray` entry, so a two-player array is
  unproven in both directions.
- `ENetMode` cannot even be located offline: every candidate value in every
  dump is 0 (standalone), and the build ships no symbols, so there is no
  value-diff to a non-zero mode.
- `AuthorityGameMode` being null on a client is the documented UE invariant
  (GameMode is server-only and not replicated), but it is **unproven here**.

## What would settle it

Two dumps from one co-op session:

1. `client_heist` - joined someone else's game as a client, standing in the
   heist with the other player present.
2. `host_heist` - hosting the same heist with a second player present.

Expected, and to be checked before any code depends on it:
`client_heist`: `[GWorld + 0x118] == 0` and `PlayerArray.Num >= 2`;
`host_heist`: `[GWorld + 0x118] != 0` and `PlayerArray.Num >= 2`.
Capture with `python %TEMP%\nztool_live\snapshot.py <name>` (the script pins `PID = 10936`, so set it to the running `OAR-Win64-Shipping.exe` PID first).
