<div align="center">

# BlueOrb — Native PC Port & Launcher for Pokémon (3DS + Game Boy / GBC)

**Static AOT PC Port, 4K / Ultrawide Runtime, Mod Manager & Offline Pokémon Bank**<br>
Play **all 8 3DS Pokémon games** (*X, Y, Omega Ruby, Alpha Sapphire, Sun, Moon, Ultra Sun, Ultra Moon*) **and all 7 Game Boy / Game Boy Color classics** (*Red, Green JP, Blue, Yellow, Gold, Silver, Crystal*) natively on **Windows, macOS (Apple Silicon) & Linux / Steam Deck** — static AOT recompilation, zero terminal.

<p>
  <a href="https://github.com/Louka2b/BlueOrb/stargazers">
    <img src="https://img.shields.io/github/stars/Louka2b/BlueOrb?style=flat&color=FFCC00&label=Stars" alt="GitHub Stars">
  </a>
  <a href="https://github.com/Louka2b/BlueOrb/releases">
    <img src="https://img.shields.io/github/downloads/Louka2b/BlueOrb/total?style=flat&color=34C759&label=Downloads" alt="Total Downloads">
  </a>
  <a href="https://github.com/Louka2b/BlueOrb/releases/latest">
    <img src="https://img.shields.io/github/v/release/Louka2b/BlueOrb?label=Latest%20Release&color=0A84FF&style=flat" alt="Latest Release">
  </a>
  <a href="https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml">
    <img src="https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml/badge.svg" alt="Build & Release">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-CC%20BY--NC%204.0-16181E?style=flat" alt="CC BY-NC 4.0 License">
  </a>
</p>

<p>
  <a href="https://recomplauncher.com/game/blueorb">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg">
      <img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="48">
    </picture>
  </a>
</p>

<p>
  <img src="https://cdn.jsdelivr.net/gh/Louka2b/BlueOrb@main/docs/assets/banner.jpg" alt="BlueOrb — Native 3DS Pokémon PC Port" width="100%">
</p>

<p>
  <a href="#supported-games"><strong>Supported Games (15 Ready)</strong></a> ·
  <a href="#quick-start"><strong>Download & Quick Start</strong></a> ·
  <a href="#features"><strong>Features</strong></a> ·
  <a href="#faq"><strong>FAQ</strong></a> ·
  <a href="#default-hotkeys"><strong>Hotkeys</strong></a> ·
  <a href="#building-from-source"><strong>Build from Source</strong></a> ·
  <a href="https://github.com/Louka2b/BlueOrb/issues"><strong>Issues</strong></a>
</p>

</div>

> [!IMPORTANT]
> **100% Legal Distribution** — This repository and its Releases contain **zero** ROM bytes, game code, sprites, boxart, music, or copyrighted Nintendo / Pokémon / Game Freak assets. You must supply your own legally dumped, decrypted `.3ds` or `.gb`/`.gbc` ROM(s) on first launch. Boxart covers are optionally fetched client-side from public community metadata (GameTDB / libretro-thumbnails) or loaded from your own local `covers/` folder.

### Why BlueOrb?
- **15 Playable Pokémon Games in One Native App** — All **8 mainline 3DS titles** (ARM11 → native machine code) plus all **7 Game Boy & Game Boy Color classics** (Gen 1 Red/Green/Blue/Yellow & Gen 2 Gold/Silver/Crystal, SM83 → C → native SDL2 executable powered by [`gb-recompiled`](https://github.com/arcanite24/gb-recompiled) with BlueOrb's custom pause menu, visual controller blueprint & Fast Forward toggle), sorted chronologically with ready-to-play titles first and WIP Gen 3–5 titles pinned at the bottom.
- **Built-in Offline Pokémon Bank + Inspector** — Transfer PC Box Pokémon across **Gen 1 (`.sav`, including active Box `0x30C0` sync), X/Y, ORAS, Sun/Moon, and Ultra Sun/Moon** (including **backward transfers** with an interactive conflict resolver, automatic `.bank.bak` backups, and a live **Pokémon Inspector** showing level, nature, OT, 4 moves, and 6 IV/EV stats on click).
- **One-Click Mods & QoL** — Integrated **GameBanana** mod browser for every title, **No Outlines (HD)**, **Trade Evolutions → Level Up**, **ORAS Version Exclusives**, per-game `.cia` updates, and automatic Gen 6/7 save language sync.
- **Cross-Platform & Steam Deck Ready** — Portable single-file `.exe` on Windows, native Apple Silicon `.dmg` on macOS, and `.AppImage` on Linux / Steam Deck with automatic controller glyphs and zero-setup Discord Rich Presence.

---

## Supported Games

| Game | Title ID | Status | Included Enhancements |
| :--- | :--- | :---: | :--- |
| **Pokémon Alpha Sapphire** | `000400000011C500` | ✅ **Ready** | Rev 2 & Update 1.4, No Outlines (HD), OR+AS Exclusives, Trade Evos → Level Up, Save Language Sync, GameBanana Mods |
| **Pokémon Omega Ruby** | `000400000011C400` | ✅ **Ready** | Rev 2 & Update 1.4, No Outlines (HD), OR+AS Exclusives, Trade Evos → Level Up, Save Language Sync, GameBanana Mods |
| **Pokémon X** | `0004000000055D00` | ✅ **Ready** | v1.0 & Update 1.5, No Outlines (HD), Trade Evos → Level Up, Save Language Sync (`SAV6XY`), GameBanana Mods |
| **Pokémon Y** | `0004000000055E00` | ✅ **Ready** | v1.0 & Update 1.5, No Outlines (HD), Trade Evos → Level Up, Save Language Sync (`SAV6XY`), GameBanana Mods |
| **Pokémon Sun** | `0004000000164800` | ✅ **Ready** | v1.0 & Update 1.1/1.2, No Outlines (HD), 60 FPS, Trade Evos → Level Up (`a/0/1/4`), Save Language Sync (`SAV7SM`), GameBanana Mods |
| **Pokémon Moon** | `0004000000175E00` | ✅ **Ready** | v1.0 & Update 1.1/1.2, No Outlines (HD), 60 FPS, Trade Evos → Level Up (`a/0/1/4`), Save Language Sync (`SAV7SM`), GameBanana Mods |
| **Pokémon Ultra Sun** | `00040000001B5000` | ✅ **Ready** | v1.0 & Update 1.2, No Outlines (HD, requires Update 1.2), 60 FPS, Trade Evos → Level Up (`a/0/1/4`), Save Language Sync (`SAV7USUM`), GameBanana Mods |
| **Pokémon Ultra Moon** | `00040000001B5100` | ✅ **Ready** | v1.0 & Update 1.2, No Outlines (HD, requires Update 1.2), 60 FPS, Trade Evos → Level Up (`a/0/1/4`), Save Language Sync (`SAV7USUM`), GameBanana Mods |
| **Pokémon Red / Green (JP) / Blue / Yellow** | `GB Gen 1` | ✅ **Ready** | Static AOT SM83 → C → native SDL2 (`gb-recompiled`), full APU audio, MBC1/3/5, BlueOrb custom pause menu, visual controller blueprint, Fast Forward toggle, 10 Save States, Pokémon Bank `.sav` sync |
| **Pokémon Gold / Silver / Crystal** | `GBC Gen 2` | ✅ **Ready** | Static AOT SM83 → C → native SDL2 (`gb-recompiled`), full GBC color, APU audio, MBC3 + RTC clock, BlueOrb custom pause menu, visual controller blueprint, Fast Forward toggle & 10 Save States |
| **Gen 3 – Gen 5** *(Ruby → White 2)* | `GBA / DS` | 🚧 **WIP** | Boxart shelf entries pinned at the bottom of the library |
| **Pokémon Bank** | `00040000000C9B00` | ✅ **Ready** | Cross-game PC Box transfers across **all 8 3DS titles + Gen 1 & Gen 2 (`.sav`)**, 3DS-style **Hexagonal Stat Radar**, PK6 ↔ PK7 conversion, backward-transfer conflict resolver & `.bank.bak` backups |

---

## Quick Start

Install and keep BlueOrb automatically updated via **[RecompLauncher](https://recomplauncher.com/game/blueorb)**, or download the standalone build for your OS from **[GitHub Releases](https://github.com/Louka2b/BlueOrb/releases/latest)**:

| Platform | Download | How to Run |
| :--- | :--- | :--- |
| **Windows (`x64`)** | [`BlueOrb-Windows-x64.exe`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Windows-x64.exe) *(or [`.zip`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Windows-x64.zip))* | Portable single-file executable — double-click to launch. |
| **macOS (`Apple Silicon M1–M5`)** | [`BlueOrb-macOS-AppleSilicon.dmg`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-macOS-AppleSilicon.dmg) | Open DMG, drag **`BlueOrb`** into **`Applications`**, then launch *(see macOS note below)*. |
| **Linux (`x64` / Steam Deck)** | [`BlueOrb-Linux-x86_64.AppImage`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Linux-x86_64.AppImage) | `chmod +x BlueOrb-Linux-x86_64.AppImage && ./BlueOrb-Linux-x86_64.AppImage` |

<details>
<summary><strong>macOS first-launch note (Gatekeeper)</strong></summary>

1. Drag **`BlueOrb`** into **`Applications`** first (do not launch it from inside the DMG).
2. On first launch, if macOS displays *"BlueOrb Not Opened"*, click **Done** (do **not** click *Move to Trash*).
3. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway**.

</details>

### First Launch Setup

1. **Select your ROM(s)** — Click any of the **8 3DS Pokémon game cards** (**Alpha Sapphire**, **Omega Ruby**, **X**, **Y**, **Sun**, **Moon**, **Ultra Sun**, or **Ultra Moon**) and click **Add .3ds ROM…**, or drag & drop your decrypted `.3ds` / `.cci` / `.cxi` file directly onto the launcher. BlueOrb strictly verifies the Title ID so each ROM always lands in its exact game slot.
2. **Choose your Installation Mode** — Before recompiling, pick **Portable Mode** *(installs everything in `./BlueOrbData` right next to the app)*, **Default System Folder**, or any **Custom Folder**. You can also change this anytime in **App Settings**.
3. **Per-Game Enhancements (Right-Click)** — Right-click any game card to configure its own ROM, optional `.cia` update (e.g. **ORAS 1.4**, **X&Y 1.5**, or **SM / USUM 1.2**), **Version Exclusives**, **Trade Evolutions → Level Up**, **No Outlines (HD)**, resolution, aspect ratio, and in-game language.
4. **Click Play** — BlueOrb fetches a portable `zig cc` compiler automatically if needed, statically compiles your ROM in parallel (`-O1` + incremental `.o` cache), resizes the window to fit the game cleanly, and launches straight in. Your save files are always preserved across updates and recompilations.

---

## Features

| Category | Highlights |
| :--- | :--- |
| **Multi-Game Launcher** | Clean Apple Dark Glass scrollable 4-column cover-art shelf covering **Gen 1–7** (15 ready-to-play games first, sorted by chronological release order, WIP Gen 3–5 pinned at the bottom), strict Title ID validation, and automatic per-game window sizing. |
| **Game Boy / GBC Static AOT** | Powered by [`arcanite24/gb-recompiled`](https://github.com/arcanite24/gb-recompiled) (MIT): recompiles legally dumped **Red, Green (JP), Blue, Yellow, Gold, Silver & Crystal** `.gb`/`.gbc` ROMs into native C + SDL2 executables with full APU audio, GBC color, MBC1/3/5 + RTC, BlueOrb's custom 5-tab pause menu (`Esc`), auto-detected visual controller blueprint, Fast Forward toggle, and 10 save states. |
| **Built-in Pokémon Bank & Inspector** | Local cross-game **PC Box** storage (100 Bank boxes, Party/Team is never touched) supporting **all 8 3DS games + Gen 1 (`.sav`, active box `0x30C0` + all 3 SRAM bank checksums)** with live **Pokémon Inspector** (level, nature, OT, 4 moves, 6 IV/EV stats), automatic **PK6 ↔ PK7** conversion, interactive **backward-transfer conflict resolver**, PokéAPI sprites & `.bank.bak` backups. |
| **Separated App & Per-Game Settings** | **App Settings** (launcher language EN/FR, automatic/custom boxart covers, Portable/Default/Custom storage, updates, Discord RPC) are cleanly separated from **Per-Game Settings** (right-click any game or edit in-game via the Pause menu — every title keeps its own independent graphics, language, and cheats profile). |
| **Per-Game Mods & GameBanana API** | Built-in **Mods Manager** with an in-modal 8-game switcher connected directly to **GameBanana** (*ORAS, X/Y, Sun/Moon, US/UM*): browse, search, download, extract, toggle, or import local `.zip` LayeredFS & texture mods per Title ID. |
| **Built-in ROM Mods & Language Sync** | Compile-time **Version Exclusives (AS + OR)** and **Trade Evolutions → Level Up** (Gen 6 & Gen 7), plus automatic **Gen 6 & Gen 7 Save Language Sync** (`SAV6AO`, `SAV6XY`, `SAV7SM`, `SAV7USUM`) with backup & CRC-16 recalculation. |
| **Native HD 3D, Ultrawide & Cheats** | Internal scaling up to `4K+` (`8x`), `4x Smooth-xBR` texture upscaling, `16x` anisotropic filtering, **No Outlines (HD)** across all 8 titles, true Hor+ **`5:3` / `16:9` / `21:9` / `32:9`** ultrawide with frustum-culling fix, inline **Cheats** tab in the Pause menu, `Tab` Fast-Forward toggle, and **`F7` Dual-Window** touch screen. |
| **Controllers & Bridges** | Real-time hot-plug schematics and button glyphs for **Xbox**, **PlayStation (DualSense / DualShock 4)**, **Switch Pro / Joy-Con**, **Steam Deck**, and **Steam Controller**, with native macOS `GameController.framework` & HID bridges. |
| **Zero-Setup Discord RPC & Auto-Updates** | Built-in Discord Rich Presence works out of the box (displays the active game, boxart, region, and BlueOrb GitHub badge), plus SHA-256 verified updates and full **RecompLauncher** support. |

---

## Default Hotkeys

Every shortcut can be customized in **Settings → Controllers**.

| Key | Action |
| :--- | :--- |
| **`F1`** / **`Esc`** | Open / Close Pause Menu (Game, Video, Audio, Controllers, Cheats, General) |
| **`Tab`** | Toggle Fast Forward On / Off |
| **`F5`** / **`F8`** | Quick Save State / Quick Load State |
| **`F6`** | Cycle Aspect Ratio (`5:3` → `16:9` → `21:9` → `32:9`) |
| **`F7`** | Detach / Re-attach Second Screen Window |
| **`F9`** | Cycle Screen Layout |
| **`F10`** | Swap Top / Bottom Screens |
| **`F11`** | Toggle Fullscreen |

---

## Building from Source

<details>
<summary><strong>Developer build instructions (macOS, Linux, Windows)</strong></summary>

### macOS (`Makefile`)

```bash
make install   # Full incremental build + install into /Applications/BlueOrb.app
make fast      # Fast rebuild of zakuro only + install into /Applications/BlueOrb.app
make test      # Run unit tests
```

### Cross-Platform CLI

```bash
# Build the 100% legal standalone BlueOrb GUI app (no ROM required) in dist/:
./blueorb release          # macOS / Linux
.\blueorb.ps1 release      # Windows PowerShell
```

</details>

---

## FAQ

<details>
<summary><strong>Is BlueOrb a 3DS emulator like Citra or Azahar?</strong></summary>

No. BlueOrb uses **static ahead-of-time (AOT) recompilation** (`3dsrecomp` + `zakuro`) to translate your legally dumped 3DS Pokémon game's ARM11 code into native PC machine code once (with automatic resume & live ETA if interrupted). After that first build, the game runs natively on your CPU and Vulkan/Metal/OpenGL GPU.

</details>

<details>
<summary><strong>Can I transfer Pokémon between X/Y, ORAS, Sun/Moon, and Ultra Sun/Moon?</strong></summary>

Yes! Click **Pokémon Bank** inside the launcher to move Pokémon between your PC Boxes across all 8 games (100 local Bank boxes; your active Party/Team is never touched). BlueOrb handles **PK6 ↔ PK7** conversion automatically and includes an interactive **backward-transfer conflict resolver** (e.g. USUM → Sun/Moon → ORAS → X/Y) that keeps your original safe in the Bank while auto-fixing incompatible items, moves, abilities, or forms.

</details>

<details>
<summary><strong>Does BlueOrb work on Steam Deck / Linux / macOS / Windows?</strong></summary>

Yes:
- **Windows x64**: single portable `BlueOrb-Windows-x64.exe` with native in-place auto-updates.
- **Linux x64 & Steam Deck**: self-contained `BlueOrb-Linux-x86_64.AppImage` with Vulkan and full Steam Deck controller glyphs.
- **macOS Apple Silicon (M1–M5)**: native `.dmg` with Metal (MoltenVK) and native `GameController.framework` support.

</details>

<details>
<summary><strong>Are my save files safe across updates and recompilations?</strong></summary>

Yes. Auto-updates only replace the launcher executable, and both Pokémon Bank and Save Language Sync verify existing CRC-16 checksums before writing and keep automatic `.bak` backups.

</details>

---

## Feedback, Support & License

- **Like BlueOrb?** Give the repository a **Star ⭐** on GitHub to help more Pokémon & recompilation fans discover the project!
- **Bug reports & feature requests**: Open an issue on **[GitHub Issues](https://github.com/Louka2b/BlueOrb/issues)** or message **`louka2b`** on Discord.
- **License**: Free to use, modify, and share for non-commercial purposes under **[CC BY-NC 4.0](LICENSE)** — **include a link to this repository** and **do not sell or use commercially**.
