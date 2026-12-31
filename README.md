<div align="center">

<img src="docs/assets/blueorb-icon.png" alt="BlueOrb Icon" width="116" height="116">

# BlueOrb

**Native Static-Recompiled Pokémon PC Port, Unified Launcher & Offline Cross-Gen Bank**

Play your legally dumped **Game Boy**, **Game Boy Color**, **Game Boy Advance**, and **Nintendo 3DS** Pokémon titles as true ahead-of-time compiled native PC applications — with **HD / Ultrawide rendering**, **Super Game Boy enhancements**, **plug-and-play controller blueprints**, and an **offline 20-game Pokémon Bank**.

<p>
  <a href="https://github.com/Louka2b/BlueOrb/stargazers"><img src="https://img.shields.io/github/stars/Louka2b/BlueOrb?style=for-the-badge&color=FFCC00&labelColor=0E1424&logo=github" alt="GitHub Stars"></a>&nbsp;<a href="https://github.com/Louka2b/BlueOrb/releases"><img src="https://img.shields.io/github/downloads/Louka2b/BlueOrb/total?style=for-the-badge&color=30D158&labelColor=0E1424" alt="Total Downloads"></a>&nbsp;<a href="https://github.com/Louka2b/BlueOrb/releases/latest"><img src="https://img.shields.io/github/v/release/Louka2b/BlueOrb?style=for-the-badge&color=0A84FF&labelColor=0E1424&label=Release" alt="Latest Release"></a>&nbsp;<a href="https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Louka2b/BlueOrb/ci.yml?style=for-the-badge&labelColor=0E1424&label=CI" alt="CI Status"></a>&nbsp;<a href="LICENSE"><img src="https://img.shields.io/badge/License-CC%20BY--NC%204.0-5E5CE6?style=for-the-badge&labelColor=0E1424" alt="CC BY-NC 4.0"></a>
</p>

<p>
  <img src="https://img.shields.io/badge/Windows_x64-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows x64">&nbsp;<img src="https://img.shields.io/badge/macOS_Apple_Silicon-1D1D1F?style=flat-square&logo=apple&logoColor=white" alt="macOS Apple Silicon">&nbsp;<img src="https://img.shields.io/badge/Linux_%2F_Steam_Deck-1A9FFF?style=flat-square&logo=steamdeck&logoColor=white" alt="Linux & Steam Deck">&nbsp;<img src="https://img.shields.io/badge/20_Playable_Titles-30D158?style=flat-square" alt="20 Playable Titles">&nbsp;<img src="https://img.shields.io/badge/Gen_1_·_2_·_3_·_6_·_7-0A84FF?style=flat-square" alt="Generations 1, 2, 3, 6 & 7">
</p>

<p>
  <a href="https://recomplauncher.com/game/blueorb"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="46"></picture></a>
</p>

<p>
  <a href="#download--quick-start"><strong>Download</strong></a> &nbsp;·&nbsp;
  <a href="#key-features"><strong>Features</strong></a> &nbsp;·&nbsp;
  <a href="#supported-games-20-titles"><strong>Supported Games</strong></a> &nbsp;·&nbsp;
  <a href="#offline-pokémon-bank"><strong>Pokémon Bank</strong></a> &nbsp;·&nbsp;
  <a href="#controllers--hotkeys"><strong>Controllers &amp; Hotkeys</strong></a> &nbsp;·&nbsp;
  <a href="#troubleshooting--logs"><strong>Logs &amp; Support</strong></a> &nbsp;·&nbsp;
  <a href="#building-from-source"><strong>Build</strong></a>
</p>

</div>

> [!IMPORTANT]
> **100% Legal Zero-ROM Distribution** — BlueOrb and its GitHub Releases contain **zero** ROM bytes, BIOS files, game code, sprites, music, or copyrighted Nintendo / Pokémon / Game Freak assets. You supply your own legally dumped, decrypted `.gb`, `.gbc`, `.gba`, or `.3ds` ROMs; BlueOrb recompiles them locally on your machine.

---

## Download & Quick Start

Install in one click with **[RecompLauncher](https://recomplauncher.com/game/blueorb)**, or grab the standalone package for your platform (all recompilers and runtimes are bundled inside — **zero external toolchain setup**):

| Platform | Download | Notes |
| :--- | :--- | :--- |
| **Windows (`x64`)** | **[`BlueOrb-Windows-x64.exe`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Windows-x64.exe)** · [`.zip`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Windows-x64.zip) | Single-file portable `.exe` with GB/GBC, GBA & 3DS recompilers embedded offline. |
| **macOS (`Apple Silicon`)** | **[`BlueOrb-macOS-AppleSilicon.dmg`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-macOS-AppleSilicon.dmg)** · [`.zip`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-macOS-AppleSilicon.zip) | Native ARM64 (M1–M5) with Metal / MoltenVK GPU vertex shaders. Drag `BlueOrb` to `Applications`. |
| **Linux (`x64` / Steam Deck)** | **[`BlueOrb-Linux-x86_64.AppImage`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Linux-x86_64.AppImage)** | Self-contained AppImage (`chmod +x` and run). Tested on Desktop Linux, SteamOS & Bazzite. |

<details>
<summary><strong>macOS first-launch instructions (Gatekeeper)</strong></summary>

1. Open the `.dmg` and drag **`BlueOrb`** into **`Applications`** (do not run it from inside the mounted DMG).
2. Launch **BlueOrb** from `Applications`. If macOS shows *"BlueOrb Not Opened"*, click **Done** (do **not** click *Move to Trash*).
3. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway**.

</details>

### Getting Started in 3 Steps

1. **Drop Your ROM** — Click any game card in the library (or drag & drop a decrypted `.gb`, `.gbc`, `.gba`, `.3ds`, or `.cia` file straight onto the window).
2. **Customize (Optional)** — Right-click any game card to attach a 3DS `.cia` update (*ORAS 1.4*, *X/Y 1.5*, *SM/USUM 1.2*), enable **No Outlines (HD)**, **Trade Evolutions → Level Up**, **Version Exclusives**, or import an existing `.sav` file.
3. **Play Natively** — BlueOrb translates your ROM to native machine code once and caches it by ROM hash. Launcher updates never force unnecessary recompilations and automatically back up all save files first.

---

## Key Features

### Three Native Static AOT Recompilation Engines

```mermaid
flowchart LR
    ROM["Your Legal ROMs<br/>(.gb · .gbc · .gba · .3ds)"] --> GB["GB / GBC Engine<br/>SM83 → C11 + SDL2"]
    ROM --> GBA["GBA Engine (Beta)<br/>ARM7TDMI → C11 + wgpu"]
    ROM --> N3DS["3DS HD Engine<br/>ARM11 → Native Code"]
    GB --> BANK["Offline Pokémon Bank<br/>100 Boxes · Gen 1/2/3/6/7"]
    GBA --> BANK
    N3DS --> BANK
```

- **3DS HD & Ultrawide Engine (Gen 6 & Gen 7)** — Native ahead-of-time ARM11 recompilation (`3dsrecomp` + `zakuro`) with **1080p (`4x`) default scaling up to 4K+**, **`16:9` / `21:9` / `32:9` ultrawide** (with automatic ORAS frustum-culling patching), **60 FPS**, **No Outlines**, **OR+AS exclusives**, **Trade Evolutions → Level Up**, **GameBanana mod browser**, **cheat manager**, **local wireless Co-op**, and a **detachable second screen (`F7`)**.
- **GB & GBC Native Engine (Gen 1 & Gen 2)** — Powered by `arcanite24/gb-recompiled` + portable Zig C/C++, featuring full **Super Game Boy (SGB)** dynamic town/battle color palettes & illustrated `256×224` ROM borders on **Red, Green (JP) & Blue** (live-switchable in `Esc → Video`), native GBC full color + MBC3 Real-Time Clock on **Yellow, Gold, Silver & Crystal**, 10 save-state slots, Fast Forward toggle, and 1-click **Return to Launcher**.
- **GBA Native Engine (Gen 3 · Beta)** — Powered by `JRickey/gba-recomp` + portable Zig C11, featuring built-in BIOS HLE (no BIOS dump needed), accurate **Seiko S-3511A Real-Time Clock** synced to your PC clock (eliminating dry-battery freezes and bypassing the Rev 0 Berry Glitch), `wgpu` LCD color/grid shaders, `128 KB` Flash `.sav` persistence, and **Return to Launcher**.

### Desktop Polish, Controllers & Auto-Updates

- **Zero-Setup Native Controllers** — Plug-and-play support with auto-detected visual blueprints and button glyphs for **Sony DualSense (PS5) & DualSense Edge**, **DualShock 4 (PS4)** *(native USB & Bluetooth HID — no Steam Input or DS4Windows required)*, **Xbox**, **Nintendo Switch Pro**, **Steam Deck**, and **Valve Steam Controller (v1 & v2)**.
- **Live Discord Rich Presence** — Displays the active Pokémon game, official boxart, region, BlueOrb badge, and Co-op party status across **all 20 GB, GBC, GBA & 3DS titles**.
- **Safe In-Place Auto-Updater** — Verifies SHA-256 checksums against GitHub Releases, automatically backs up every save file before updating, works both standalone and inside RecompLauncher, and preserves your compiled game cache.

---

## Supported Games (20 Titles)

| Platform | Titles | Status | Highlights & Save / Bank Support |
| :--- | :--- | :---: | :--- |
| **Game Boy** *(Gen 1)* | **Red**, **Green (JP)**, **Blue**, **Yellow** | ✅ **Ready** | Native AOT C + SDL2, **Super Game Boy colors & borders** *(Red/Green/Blue)*, GBC color *(Yellow)*, 10 save states, Bank (`12` boxes · `20`/box) |
| **Game Boy Color** *(Gen 2)* | **Gold**, **Silver**, **Crystal** | ✅ **Ready** | Native AOT C + SDL2, full GBC color, MBC3 Real-Time Clock, 10 save states, Bank (`14` boxes · `20`/box) |
| **Game Boy Advance** *(Gen 3)* | **Ruby**, **Sapphire**, **FireRed**, **LeafGreen**, **Emerald** | 🧪 **Beta** | Native AOT ARM7TDMI → C11, built-in BIOS HLE, live S-3511A RTC clock, `128 KB` Flash `.sav`, Bank (`14` boxes · `30`/box) |
| **Nintendo 3DS** *(Gen 6 · Kalos)* | **Pokémon X**, **Pokémon Y** | ✅ **Ready** | v1.0 & Update 1.5, HD / Ultrawide, No Outlines, Trade Evos → Level Up, Save Language Sync (`SAV6XY`), Bank (`31` boxes · `30`/box) |
| **Nintendo 3DS** *(Gen 6 · Hoenn)* | **Omega Ruby**, **Alpha Sapphire** | ✅ **Ready** | Rev 2 & Update 1.4, HD / Ultrawide, No Outlines, OR+AS Exclusives, Trade Evos → Level Up, Co-op, Bank (`31` boxes · `30`/box) |
| **Nintendo 3DS** *(Gen 7 · Alola)* | **Pokémon Sun**, **Pokémon Moon** | ✅ **Ready** | v1.0 & Update 1.2, HD / Ultrawide, 60 FPS, No Outlines, Trade Evos → Level Up, MemeCrypto signing (`SAV7SM`), Bank (`32` boxes · `30`/box) |
| **Nintendo 3DS** *(Gen 7 · Alola)* | **Ultra Sun**, **Ultra Moon** | ✅ **Ready** | v1.0 & Update 1.2, HD / Ultrawide, 60 FPS, No Outlines *(with Update 1.2)*, Trade Evos → Level Up (`SAV7USUM`), Bank (`32` boxes · `30`/box) |
| **Nintendo DS** *(Gen 4–5)* | *Diamond, Pearl, Platinum, HG/SS, Black/White 1 & 2* | 🚧 **WIP** | Planned library slots pinned at the bottom of the launcher |

---

## Offline Pokémon Bank

Open **Pokémon Bank** directly from the launcher (or via `--pokebank` in RecompLauncher) to store and transfer Pokémon across **all 20 playable titles** with zero servers and zero subscriptions:

- **100 Local Cloud-Style Boxes (`3,000` Pokémon)** — Stored locally in `pokebank/bank.bin` with automatic `.bank.bak` rolling backups.
- **Cross-Generation Conversion (`PK1` ↔ `PK2` ↔ `PK3` ↔ `PK6` ↔ `PK7`)** — Respects each game's native PC box layout and capacity (`20`/box in `5×4` grid for GB/GBC; `30`/box in `6×5` grid for GBA, 3DS & Bank) while never touching your active Party.
- **3DS-Style Hexagonal Stat Radar** — Select any Pokémon and click **See Stats** to inspect its real calculated HP/Atk/Def/SpA/SpD/Spe stats, IVs (`0–31`), EVs (`0–252`), Nature modifiers, level, OT, shiny status, and moves.
- **Smart Backward-Transfer Conflict Resolver** — Automatically blocks or adapts species, Alolan forms, held items, moves, and abilities that do not exist in an older target generation, and re-computes all save checksums & RSA/MemeCrypto signatures on save.

---

## Controllers & Hotkeys

All keyboard and gamepad bindings can be remapped visually in **Settings → Controllers** or in-game via **`Esc`**.

| Shortcut | Action |
| :--- | :--- |
| **`Esc`** / **`F1`** | Open / Close In-Game Pause Menu *(Game, Video, Audio, Controllers, Cheats, General)* |
| **`Tab`** | Toggle Fast Forward On / Off |
| **`F5`** / **`F8`** | Quick Save State / Quick Load State |
| **`F6`** | Cycle Aspect Ratio *(`5:3` → `16:9` → `21:9` → `32:9`, 3DS)* |
| **`F7`** | Detach / Re-attach Second Screen Window *(3DS)* |
| **`F9`** / **`F10`** | Cycle Screen Layout / Swap Top & Bottom Screens *(3DS)* |
| **`F11`** | Toggle Fullscreen |

> [!TIP]
> **Using a DualSense (PS5) or DualShock 4 on Windows?** Connect directly via USB or Bluetooth **without** launching through Steam Input — BlueOrb includes a native Sony HID driver so PlayStation controllers work out of the box with PlayStation glyphs and zero double inputs.

---

## Troubleshooting & Logs

- **1-Click Log Access (`blue_orb.log`)** — Click the **`Logs`** button in the top-right header of the Home Screen (or in **Settings → General → Diagnostics & Logs**) to reveal **`blue_orb.log`** directly in Finder / Explorer, ready to drag and drop into a GitHub Issue or Discord message.
- **3DS Decrypted ROMs & Updates** — 3DS games must be **decrypted** dumps (`.3ds`, `.cci`, or `.cxi`), and 3DS updates must stay as decrypted **`.cia`** files (do not convert update `.cia` files to `.cci`).
- **Save File Safety** — Use **Right-Click → Open Save Files** on any game card to access or back up your raw `.sav` / `main` save files directly.

---

## Building from Source

```bash
# macOS (incremental development & /Applications/BlueOrb.app install)
make install          # Full build + install into /Applications/BlueOrb.app
make fast             # Fast incremental UI/runtime rebuild + install
make test             # Run the full unit test suite

# Cross-platform standalone release builder (outputs to dist/)
./blueorb release     # macOS / Linux
.\blueorb.ps1 release # Windows PowerShell
```

---

<p align="center">
  <img src="docs/assets/banner.jpg" alt="BlueOrb Original Artwork" width="100%">
</p>

## Credits & License

- **Built Upon**: [`3dsrecomp`](https://github.com/fearkov/3dsrecomp) & [`zakuro`](https://github.com/fearkov/zakuro), [`JRickey/gba-recomp`](https://github.com/JRickey/gba-recomp) *(MIT / Apache-2.0)*, [`arcanite24/gb-recompiled`](https://github.com/arcanite24/gb-recompiled) *(MIT)*, and MIT controller vector blueprints by AL2009man.
- **Feedback & Community**: Open a ticket on **[GitHub Issues](https://github.com/Louka2b/BlueOrb/issues)**, reach out to **`@louka2b`** on Discord, or leave a **Star ⭐** on the repository.
- **License**: Distributed under **[CC BY-NC 4.0](LICENSE)** — free to use, modify, and share for **non-commercial** purposes with attribution to this repository.
