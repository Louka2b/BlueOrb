<div align="center">

# Pokémon Alpha Sapphire — Native PC Remake (BlueOrb)

**A static AOT PC port & HD / Ultrawide runtime for Pokémon Alpha Sapphire (*CTR-P-ECLA*, Rev 2 & Update 1.4)**<br>
Compiles your own decrypted Nintendo 3DS `.3ds` copy into a native desktop executable — zero emulator, zero terminal.

<p>
  <a href="https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml">
    <img src="https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml/badge.svg" alt="Build & Release">
  </a>
  <a href="https://github.com/Louka2b/BlueOrb/releases/latest">
    <img src="https://img.shields.io/github/v/release/Louka2b/BlueOrb?label=Latest%20Release&color=0284C7&style=flat" alt="Latest Release">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-CC%20BY--NC%204.0-0F172A?style=flat" alt="CC BY-NC 4.0 License">
  </a>
  <a href="https://github.com/Louka2b/BlueOrb/releases/latest">
    <img src="https://img.shields.io/badge/Platforms-macOS%20ARM64%20%7C%20Windows%20x64%20%7C%20Linux%20x64-0E3B68?style=flat" alt="Platforms">
  </a>
</p>

<p>
  <a href="https://recomplauncher.com/game/blueorb">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg">
      <img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="46">
    </picture>
  </a>
</p>

<img src="tools/blueorb/src/launcher_bg.jpg" alt="BlueOrb — Pokémon Alpha Sapphire Native PC Remake" width="100%">

<p>
  <a href="#quick-start"><strong>Quick Start</strong></a> ·
  <a href="#features"><strong>Features</strong></a> ·
  <a href="#default-hotkeys"><strong>Hotkeys</strong></a> ·
  <a href="#building-from-source"><strong>Build from Source</strong></a> ·
  <a href="https://github.com/Louka2b/BlueOrb/issues"><strong>Report a Bug</strong></a>
</p>

</div>

> [!IMPORTANT]
> **100% Legal Distribution** — This repository and its Releases contain **zero** ROM bytes, game code, sprites, music, or copyrighted Nintendo / Pokémon / Game Freak assets. You must supply your own legally dumped, decrypted `.3ds` ROM on first launch.

---

## Quick Start

Install automatically via **[RecompLauncher](https://recomplauncher.com/game/blueorb)**, or download the standalone build for your OS from **[GitHub Releases](https://github.com/Louka2b/BlueOrb/releases/latest)**:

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

1. **Select your ROM** — Click **Browse…** or drag & drop your decrypted `.3ds` / `.cci` / `.cxi` file onto the launcher window.
2. **Optional enhancements** — Before compiling, you can attach your decrypted **Update 1.4 (`.cia`)** (`+ Update .cia (1.4)` or drag & drop), enable **Omega Ruby exclusives**, or switch **trade evolutions to level-up**.
3. **Click Play** — BlueOrb fetches a portable `zig cc` compiler automatically if needed, statically compiles your ROM into native machine code, updates the app icon to your ROM's icon, and launches straight into the game.
4. **Every launch after** — Opening **BlueOrb** boots straight into Pokémon Alpha Sapphire. Your save files are always preserved across updates and recompilations.

---

## Features

| Category | Highlights |
| :--- | :--- |
| **Native HD 3D Rendering** | Internal scaling up to `4K+` (`8x`), real-time `4x Smooth-xBR` texture upscaling, `16x` anisotropic filtering, and optional **No Outlines (HD)** for both Rev 2 and Update 1.4. |
| **True Hor+ Ultrawide** | Native `5:3`, `16:9`, `21:9`, and `32:9` with properly proportioned 2D battle HUD sprites and an automatic ORAS frustum-culling fix so doors, props, and NPCs never pop out at the edges. |
| **Smooth 2x Interpolation** | Optional 60 Hz frame interpolation with UV-atlas and multi-texture guards to prevent flickering or texture glitches on Pokémon and NPC sprites. |
| **Dual-Window Touch Screen** | Press **`F7`** to detach the bottom touch screen into an independent window with zero-copy GPU presentation and mouse touch input. |
| **Automatic Controller Schematics** | Real-time hot-plug detection with dedicated schematics and button glyphs for **Xbox**, **PlayStation (DualSense / DualShock 4)**, **Nintendo Switch Pro / Joy-Con**, **Steam Deck**, **Steam Controller (2026 Triton / v2)**, and a neutral generic fallback. |
| **Native macOS & HID Bridges** | Built-in macOS `GameController.framework` bridge (including Xbox Elite Series 2) and native Steam Controller HID support, plus full keyboard & gamepad remapping before and during gameplay. |
| **Update 1.4 & ROM Mods** | Native support for decrypted 3DS **Update 1.4 (`.cia`)** plus optional compile-time **Omega Ruby exclusives** and **level-up trade evolutions** *(official 3DS online services were discontinued by Nintendo in April 2024)*. |
| **Auto-Updates & Discord RPC** | SHA-256 verified in-place launcher updates that preserve saves, zero-setup Discord Rich Presence, and one-click build cache cleanup. |

---

## Default Hotkeys

Every shortcut can be customized in **Settings → Controls → Keyboard & Shortcuts**.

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
- **License**: Free to use, modify, and share for non-commercial purposes under **[CC BY-NC 4.0](LICENSE)** — **credit `Louka2b`** (with a link to this repository) and **do not sell or use commercially**.
