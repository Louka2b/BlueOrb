<div align="center">

# BlueOrb — Pokémon Alpha Sapphire & Omega Ruby Native PC Port

**A static AOT PC port & HD / Ultrawide runtime for Pokémon Alpha Sapphire (*000400000011C500*) & Pokémon Omega Ruby (*000400000011C400*) — Rev 2 & Update 1.4**<br>
Compiles your own decrypted Nintendo 3DS `.3ds` copies into native desktop executables — zero emulator, zero terminal.

<p>
  <a href="https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml">
    <img src="https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml/badge.svg" alt="Build & Release">
  </a>
  <a href="https://github.com/Louka2b/BlueOrb/releases/latest">
    <img src="https://img.shields.io/github/v/release/Louka2b/BlueOrb?label=Latest%20Release&color=0A84FF&style=flat" alt="Latest Release">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-CC%20BY--NC%204.0-16181E?style=flat" alt="CC BY-NC 4.0 License">
  </a>
  <a href="https://github.com/Louka2b/BlueOrb/releases/latest">
    <img src="https://img.shields.io/badge/Platforms-macOS%20ARM64%20%7C%20Windows%20x64%20%7C%20Linux%20x64-0A84FF?style=flat" alt="Platforms">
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
  <img src="https://github.com/Louka2b/BlueOrb/blob/main/tools/blueorb/src/launcher_bg.jpg?raw=true" alt="BlueOrb — Pokémon Alpha Sapphire & Omega Ruby Native PC Port" width="100%">
</p>

<p>
  <a href="#quick-start"><strong>Quick Start</strong></a> ·
  <a href="#features"><strong>Features</strong></a> ·
  <a href="#default-hotkeys"><strong>Hotkeys</strong></a> ·
  <a href="#building-from-source"><strong>Build from Source</strong></a> ·
  <a href="https://github.com/Louka2b/BlueOrb/issues"><strong>Report a Bug</strong></a>
</p>

</div>

> [!IMPORTANT]
> **100% Legal Distribution** — This repository and its Releases contain **zero** ROM bytes, game code, sprites, music, or copyrighted Nintendo / Pokémon / Game Freak assets. You must supply your own legally dumped, decrypted `.3ds` ROM(s) on first launch.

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

1. **Choose your Installation Mode** — Pick **Portable Mode** *(installs everything in `./BlueOrbData` right next to the app)*, **Default System Folder**, or any **Custom Folder** on your drives. You can switch anytime in **Settings → General**.
2. **Select your ROM(s)** — Click **Browse…** or drag & drop your decrypted **Pokémon Alpha Sapphire** and/or **Pokémon Omega Ruby** `.3ds` / `.cci` / `.cxi` file. Both versions can be configured simultaneously and switched with one click in the launcher.
3. **Optional enhancements** — Attach your decrypted **Update 1.4 (`.cia`)**, toggle **Version Exclusives (AS + OR)** *(adds Omega Ruby exclusives to Alpha Sapphire, and Alpha Sapphire exclusives to Omega Ruby)*, or enable **Trade Evolutions → Level Up**.
4. **Click Play** — BlueOrb fetches a portable `zig cc` compiler automatically if needed, statically compiles your ROM into native machine code, and launches straight into the game. Your save files are always preserved across updates and recompilations.

---

## Features

| Category | Highlights |
| :--- | :--- |
| **Dual ORAS Support** | Full simultaneous support for both **Pokémon Alpha Sapphire** (`000400000011C500`) and **Pokémon Omega Ruby** (`000400000011C400`) with a built-in launcher switcher, independent saves, and RecompLauncher integration. |
| **Portable / Custom Install** | Choose **Portable** (next to `.exe` / `.AppImage`), **Default**, or **Custom** install folder on first launch or anytime in Settings — all settings, saves, mods, cache, and compiled libraries stay in one place. |
| **In-App Mods & GameBanana API** | Built-in **Mods Manager** connected directly to **GameBanana** (*Pokémon ORAS*): browse, search, download, extract, enable/disable, or import local `.zip` LayeredFS & texture mods in one click. |
| **Version Exclusives & Trade Evos** | Built-in compile-time ROM mods: mix **Omega Ruby Pokémon into Alpha Sapphire** and **Alpha Sapphire Pokémon into Omega Ruby**, plus convert **trade evolutions to Level Up** *(saves stay 100% compatible)*. |
| **Automatic Language Sync** | Changing **Game & System Language** (*English, Français, Japanese, Deutsch, Español, Italiano*) updates both the 3DS system language and your existing ORAS `main` save file automatically (with backup & CRC-16 recalculation). |
| **Native HD 3D & Ultrawide** | Internal scaling up to `4K+` (`8x`), `4x Smooth-xBR` texture upscaling, `16x` anisotropic filtering, **No Outlines (HD)**, true Hor+ **`5:3` / `16:9` / `21:9` / `32:9`** ultrawide with frustum-culling fix, optional `60 Hz` interpolation, and **`F7` Dual-Window** touch screen. |
| **Controllers & Bridges** | Real-time hot-plug schematics and button glyphs for **Xbox**, **PlayStation (DualSense / DualShock 4)**, **Switch Pro / Joy-Con**, **Steam Deck**, and **Steam Controller**, with native macOS `GameController.framework` & HID bridges. |
| **Auto-Updates & Discord RPC** | SHA-256 verified in-place updates (or automatic updates via **RecompLauncher**), zero-setup Discord Rich Presence with live Hoenn zone names, and a clean Apple-inspired dark glass UI. |

---

## Default Hotkeys

Every shortcut can be customized in **Settings → Controllers**.

| Key | Action |
| :--- | :--- |
| **`F1`** / **`Esc`** | Open / Close Settings & Save States menu |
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

## Feedback & License

- **Bug reports & feature requests**: Open an issue on **[GitHub Issues](https://github.com/Louka2b/BlueOrb/issues)** or message **`louka2b`** on Discord.
- **License**: Free to use, modify, and share for non-commercial purposes under **[CC BY-NC 4.0](LICENSE)** — **include a link to this repository** and **do not sell or use commercially**.
