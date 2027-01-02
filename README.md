<div align="center">

<img src="docs/assets/blueorb-icon.png" alt="BlueOrb" width="148" height="148">

# BlueOrb

**Native static-recompiled Pokémon PC launcher & offline cross-generation Bank**<br>
Windows · macOS (Apple Silicon) · Linux & Steam Deck

<p>
  <a href="https://github.com/Louka2b/BlueOrb/stargazers"><img src="https://img.shields.io/github/stars/Louka2b/BlueOrb?style=for-the-badge&logo=github&logoColor=white&color=FFCC00&labelColor=0E1424&label=Stars" alt="GitHub Stars"></a>&nbsp;<a href="https://github.com/Louka2b/BlueOrb/releases"><img src="https://img.shields.io/github/downloads/Louka2b/BlueOrb/total?style=for-the-badge&logo=icloud&logoColor=white&color=30D158&labelColor=0E1424&label=Downloads" alt="Total Downloads"></a>&nbsp;<a href="https://github.com/Louka2b/BlueOrb/releases/latest"><img src="https://img.shields.io/github/v/release/Louka2b/BlueOrb?style=for-the-badge&logo=rocket&logoColor=white&color=0A84FF&labelColor=0E1424&label=Release" alt="Latest Release"></a>&nbsp;<a href="https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Louka2b/BlueOrb/ci.yml?style=for-the-badge&logo=githubactions&logoColor=white&labelColor=0E1424&label=CI" alt="Build Status"></a>&nbsp;<a href="LICENSE"><img src="https://img.shields.io/badge/License-CC_BY--NC_4.0-5E5CE6?style=for-the-badge&logo=creativecommons&logoColor=white&labelColor=0E1424" alt="License"></a>
</p>

<p>
  <img src="https://img.shields.io/badge/Windows_x64-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Windows x64">&nbsp;<img src="https://img.shields.io/badge/macOS_Apple_Silicon-1D1D1F?style=for-the-badge&logo=apple&logoColor=white" alt="macOS Apple Silicon">&nbsp;<img src="https://img.shields.io/badge/Linux_%2F_Steam_Deck-1A9FFF?style=for-the-badge&logo=steamdeck&logoColor=white" alt="Linux & Steam Deck">
</p>

<p>
  <a href="https://recomplauncher.com/game/blueorb"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="54"></picture></a>
</p>

</div>

---

## Download

Install automatically via **[RecompLauncher](https://recomplauncher.com/game/blueorb)**, or download a standalone build (all recompilers and runtimes are bundled offline):

| System | Package | Quick Setup |
| :--- | :--- | :--- |
| **Windows (x64)** | [**`BlueOrb-Windows-x64.exe`**](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Windows-x64.exe) | Single portable executable — download and run. |
| **macOS (Apple Silicon)** | [**`BlueOrb-macOS-AppleSilicon.zip`**](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-macOS-AppleSilicon.zip) | Unzip and drag `BlueOrb.app` to `Applications`. On first launch: **System Settings → Privacy & Security → Open Anyway**. |
| **Linux (x64 / Steam Deck / Bazzite)** | [**`BlueOrb-Linux-x86_64.AppImage`**](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Linux-x86_64.AppImage) | `chmod +x BlueOrb-Linux-x86_64.AppImage && ./BlueOrb-Linux-x86_64.AppImage` |

> [!NOTE]
> **Zero-ROM Policy:** BlueOrb includes **no** ROMs, BIOS files, game code, or copyrighted Nintendo / Pokémon assets. Supply your own legally dumped, decrypted `.gb`, `.gbc`, `.gba`, `.nds`, or `.3ds` files (plus optional decrypted `.cia` updates for 3DS).

---

## Overview

BlueOrb compiles your own Pokémon ROMs ahead-of-time into native PC code once and caches them by ROM hash — launcher updates never force unnecessary recompilations and never touch your saves.

- **4 Native Engines (GB/GBC, GBA, DS WIP, 3DS)** — Static AOT recompilation for **Nintendo 3DS** (`ARM11`), **Game Boy Advance** (`ARM7TDMI`), and **Game Boy / Game Boy Color** (`SM83`), plus experimental **Nintendo DS** (`ndsrecomp` + recompiled FreeBIOS), bundled 100% offline with portable Zig.
- **Offline Cross-Gen Pokémon Bank** — 100 local boxes (`3,000` slots) supporting transfers across **Gen 1, Gen 2, Gen 3, Gen 4/5 (DS WIP), Gen 6 & Gen 7**, complete with a 3DS-style hexagonal stat radar (`See Stats`), custom box names, backward-transfer conflict resolver, checksum/MemeCrypto signing, and automatic `.bank.bak` backups.
- **Visual & Gameplay Enhancements** — 1080p (`4x`) to 4K+ & ultrawide (`16:9` / `21:9` / `32:9`) on 3DS, **Super Game Boy** palettes & custom/TheBezelProject borders with **Border Gallery & Auto-Fit** on GB/GBC & GBA, live Real-Time Clock (`MBC3` & `S-3511A`), No Outlines (HD), Trade Evolutions → Level Up, GameBanana mods, cheats, and Co-op.
- **Native Controllers & Desktop Integration** — Plug-and-play blueprints and glyphs for **DualSense (PS5) / DualShock 4** *(native USB & Bluetooth HID, no Steam Input needed)*, **Xbox**, **Switch Pro**, **Steam Deck** & **Steam Controller**, plus **Discord Rich Presence**, SHA-256 auto-updates, **Return to Launcher**, and 1-click **`Logs`** (`blue_orb.log`).

---

## Supported Games

| Generation | Titles | Engine | Status |
| :--- | :--- | :--- | :---: |
| **Gen 1 · Game Boy** | Red, Green *(JP)*, Blue, Yellow | `gb-recompiled` *(SGB colors, custom borders & Auto-Fit)* | Ready |
| **Gen 2 · Game Boy Color** | Gold, Silver, Crystal | `gb-recompiled` *(GBC color, MBC3 RTC & borders)* | Ready |
| **Gen 3 · Game Boy Advance** | Ruby, Sapphire, FireRed, LeafGreen, Emerald | `gba-recomp` *(BIOS HLE, S-3511A RTC & borders)* | Ready |
| **GBC / GBA / 3DS Side Games** | Trading Card Game, Mystery Dungeon: Red Rescue Team, Pinball: Ruby & Sapphire, Super Mystery Dungeon (3DS) | `gb-recompiled` / `gba-recomp` / `zakuro` *(no Pokémon Bank)* | Ready |
| **Gen 4 · Nintendo DS** | Diamond, Pearl, Platinum, HeartGold, SoulSilver | `ndsrecomp` *(FreeBIOS AOT, 3DS HUD, live Dual Window, Tab Speed Up)* | WIP |
| **Gen 5 · Nintendo DS** | Black, White, Black 2, White 2 | `ndsrecomp` *(FreeBIOS AOT, NTR-031 IR Flash, 3DS HUD & Controller Schematic)* | WIP |
| **Gen 6 · Nintendo 3DS** | X, Y, Omega Ruby, Alpha Sapphire | `3dsrecomp` + `zakuro` *(HD, Ultrawide, Mods, Co-op)* | Ready |
| **Gen 7 · Nintendo 3DS** | Sun, Moon, Ultra Sun, Ultra Moon | `3dsrecomp` + `zakuro` *(HD, Ultrawide, 60 FPS, Mods)* | Ready |
| **Cross-Gen Utility** | **Offline Pokémon Bank** *(all 29 main-series titles, Gen 4/5 WIP)* | `PK1` / `PK2` / `PK3` / `PK4` / `PK5` / `PK6` / `PK7` | Ready |
| **Classic Side Games** | Colosseum, XD, Stadium 1 & 2, Snap, Battle Revolution, PokéPark, Explorers of Sky, Ranger 1–3, Conquest… | — | Soon |

---

## Shortcuts

All keyboard and controller bindings can be customized in **Settings → Controllers** or in-game (`Esc`).

| Key | Action |
| :--- | :--- |
| `Esc` / `F1` | Open / close in-game menu |
| `Tab` | Toggle Fast Forward |
| `F5` / `F8` | Quick Save / Quick Load state |
| `F6` | Cycle aspect ratio (`5:3` → `16:9` → `21:9` → `32:9`, 3DS) |
| `F7` | Detach / attach second screen window (3DS & DS via `Esc` → Video) |
| `F9` / `F10` | Cycle layout / swap screens (3DS) |
| `F11` | Toggle fullscreen |

---

## Troubleshooting

- **Logs (`blue_orb.log`)** — Click **`Logs`** in the top-right bar of the Home Screen to highlight `blue_orb.log` directly in Finder / Explorer when reporting an issue.
- **PlayStation Controllers on Windows** — Connect your DualSense / DualShock 4 directly without Steam Input to avoid duplicate virtual XInput events.
- **3DS ROMs & Updates** — ROMs must be decrypted (`.3ds` / `.cci` / `.cxi`); game updates must remain decrypted `.cia` files.

---

## Build from Source

```bash
# macOS
make install          # Full build + install to /Applications/BlueOrb.app
make fast             # Incremental rebuild + install
make test             # Run unit tests

# Standalone release package (dist/)
./blueorb release     # macOS / Linux
.\blueorb.ps1 release # Windows PowerShell
```

---

## Credits & License

Built on [`3dsrecomp`](https://github.com/fearkov/3dsrecomp), [`zakuro`](https://github.com/fearkov/zakuro), [`JRickey/gba-recomp`](https://github.com/JRickey/gba-recomp), [`arcanite24/gb-recompiled`](https://github.com/arcanite24/gb-recompiled), and [`RetroPortingToolKit/ndsrecomp`](https://github.com/RetroPortingToolKit/ndsrecomp), with controller vectors by AL2009man.

Questions or bug reports: **[GitHub Issues](https://github.com/Louka2b/BlueOrb/issues)** or **`@louka2b`** on Discord.<br>
Licensed under **[CC BY-NC 4.0](LICENSE)** (non-commercial use with attribution).
