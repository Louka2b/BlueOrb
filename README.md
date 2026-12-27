<div align="center">

# BlueOrb

### Native Static-Recompiled PC Port, Launcher & Offline Pokémon Bank
**15 Playable Pokémon Games** — **Gen 1 · Gen 2 · Gen 6 · Gen 7** — running natively on **Windows**, **macOS (Apple Silicon)** & **Linux / Steam Deck**.

<p>
  <a href="https://github.com/Louka2b/BlueOrb/stargazers">
    <img src="https://img.shields.io/github/stars/Louka2b/BlueOrb?style=for-the-badge&color=FFCC00&labelColor=16181E&logo=github" alt="GitHub Stars">
  </a>
  <a href="https://github.com/Louka2b/BlueOrb/releases">
    <img src="https://img.shields.io/github/downloads/Louka2b/BlueOrb/total?style=for-the-badge&color=30D158&labelColor=16181E" alt="Downloads">
  </a>
  <a href="https://github.com/Louka2b/BlueOrb/releases/latest">
    <img src="https://img.shields.io/github/v/release/Louka2b/BlueOrb?style=for-the-badge&color=0A84FF&labelColor=16181E&label=Release" alt="Latest Release">
  </a>
  <a href="https://github.com/Louka2b/BlueOrb/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/Louka2b/BlueOrb/ci.yml?style=for-the-badge&labelColor=16181E&label=CI" alt="Build Status">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-CC%20BY--NC%204.0-5E5CE6?style=for-the-badge&labelColor=16181E" alt="CC BY-NC 4.0">
  </a>
</p>

<p>
  <img src="https://img.shields.io/badge/Windows_x64-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows">
  <img src="https://img.shields.io/badge/macOS_Apple_Silicon-1D1D1F?style=flat-square&logo=apple&logoColor=white" alt="macOS">
  <img src="https://img.shields.io/badge/Linux_%2F_Steam_Deck-1A9FFF?style=flat-square&logo=steamdeck&logoColor=white" alt="Linux & Steam Deck">
  <img src="https://img.shields.io/badge/15_Games_Ready-30D158?style=flat-square" alt="15 Games Ready">
</p>

<p>
  <a href="https://recomplauncher.com/game/blueorb">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg">
      <img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="46">
    </picture>
  </a>
</p>

<p>
  <img src="https://cdn.jsdelivr.net/gh/Louka2b/BlueOrb@main/docs/assets/banner.jpg" alt="BlueOrb — Native Pokémon PC Port & Launcher" width="100%">
</p>

<p>
  <a href="#quick-start"><strong>Download</strong></a> &nbsp;·&nbsp;
  <a href="#supported-games"><strong>Supported Games (15)</strong></a> &nbsp;·&nbsp;
  <a href="#highlights"><strong>Highlights</strong></a> &nbsp;·&nbsp;
  <a href="#default-hotkeys"><strong>Hotkeys</strong></a> &nbsp;·&nbsp;
  <a href="#faq"><strong>FAQ</strong></a> &nbsp;·&nbsp;
  <a href="#building-from-source"><strong>Build</strong></a> &nbsp;·&nbsp;
  <a href="https://github.com/Louka2b/BlueOrb/issues"><strong>Issues</strong></a>
</p>

</div>

> [!IMPORTANT]
> **100% Legal Distribution** — This repository and its Releases contain **zero** ROM bytes, game code, sprites, boxart, music, or copyrighted Nintendo / Pokémon / Game Freak assets. You must supply your own legally dumped, decrypted `.3ds` or `.gb`/`.gbc` ROM(s) on first launch. Boxart covers are optionally fetched client-side from public community metadata (GameTDB / libretro-thumbnails) or loaded from your local `covers/` folder.

---

## Highlights

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Native 3DS Engine (8 Games)</h3>
      Statically recompiles <strong>X, Y, Omega Ruby, Alpha Sapphire, Sun, Moon, Ultra Sun &amp; Ultra Moon</strong> (ARM11 → native machine code) with <code>4K+</code> internal scaling, true Hor+ <strong>16:9 / 21:9 / 32:9</strong> ultrawide, <strong>No Outlines (HD)</strong>, <strong>60 FPS</strong>, <code>F7</code> dual-window touch screen, inline Cheats, and automatic Gen 6/7 save language sync.
    </td>
    <td width="50%" valign="top">
      <h3>Native GB &amp; GBC Engine (7 Games)</h3>
      Powered by <a href="https://github.com/arcanite24/gb-recompiled"><code>gb-recompiled</code></a> (MIT): recompiles <strong>Red, Green (JP), Blue, Yellow, Gold, Silver &amp; Crystal</strong> into native C + SDL2 executables with full APU audio, GBC color, MBC1/3/5 + RTC, BlueOrb's custom 5-tab pause menu, auto-detected visual controller blueprint, <strong>Fast Forward toggle</strong>, and 10 save states.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Offline Pokémon Bank + 3DS Stat Radar</h3>
      Transfer PC Box Pokémon across <strong>all 15 playable games</strong> (Gen 1 <code>.sav</code> active box <code>0x30C0</code>, Gen 2 <code>.sav</code> 14 boxes, Gen 6 &amp; Gen 7) with per-game capacity limits (20/box GB/GBC, 30/box 3DS), a <strong>3DS-style Hexagonal Stat Radar</strong> (computed stats, IVs, EVs, nature &amp; moves), backward-transfer conflict resolver, and automatic <code>.bank.bak</code> backups.
    </td>
    <td width="50%" valign="top">
      <h3>Mods, Controllers &amp; Zero-Setup UX</h3>
      Built-in <strong>GameBanana</strong> mod browser per 3DS title, compile-time <strong>Version Exclusives</strong> &amp; <strong>Trade Evolutions → Level Up</strong>, hot-plug schematics for <strong>Xbox, PlayStation, Switch Pro, Steam Deck &amp; Steam Controller</strong>, Portable/Custom storage modes, Discord Rich Presence, and SHA-256 verified auto-updates.
    </td>
  </tr>
</table>

---

## Quick Start

Install and keep BlueOrb updated automatically via **[RecompLauncher](https://recomplauncher.com/game/blueorb)**, or download the standalone release for your OS:

| Platform | Download | Setup |
| :--- | :--- | :--- |
| **Windows (`x64`)** | [`BlueOrb-Windows-x64.exe`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Windows-x64.exe) · [`.zip`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Windows-x64.zip) | Portable single-file executable — double-click to launch. |
| **macOS (`Apple Silicon`)** | [`BlueOrb-macOS-AppleSilicon.dmg`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-macOS-AppleSilicon.dmg) | Drag **`BlueOrb`** into **`Applications`**, then launch *(see note below)*. |
| **Linux (`x64` / Steam Deck)** | [`BlueOrb-Linux-x86_64.AppImage`](https://github.com/Louka2b/BlueOrb/releases/latest/download/BlueOrb-Linux-x86_64.AppImage) | `chmod +x BlueOrb-Linux-x86_64.AppImage && ./BlueOrb-Linux-x86_64.AppImage` |

<details>
<summary><strong>macOS first-launch note (Gatekeeper)</strong></summary>

1. Drag **`BlueOrb`** into **`Applications`** first (do not launch from inside the DMG).
2. If macOS displays *"BlueOrb Not Opened"*, click **Done** (do **not** click *Move to Trash*).
3. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway**.

</details>

<details>
<summary><strong>First-launch walkthrough (ROMs, Updates &amp; Storage)</strong></summary>

1. **Add your ROM(s)** — Click any of the **15 ready game cards** and pick your legally dumped `.3ds`/`.cci`/`.cxi` or `.gb`/`.gbc` file (or drag & drop directly onto the launcher).
2. **Choose Storage Mode** — Pick **Portable Mode** (`./BlueOrbData`), **Default System Folder**, or any **Custom Folder**.
3. **Configure Per-Game Options (Right-Click)** — Attach optional 3DS `.cia` updates (*ORAS 1.4*, *X/Y 1.5*, *SM/USUM 1.2*), toggle **Version Exclusives**, **Trade Evolutions → Level Up**, **No Outlines (HD)**, or import a `.sav` directly for GB/GBC games.
4. **Click Play** — BlueOrb compiles natively once, closes the launcher cleanly into your game, and preserves your saves across all updates.

</details>

---

## Supported Games

| Generation | Titles | Status | Key Features |
| :--- | :--- | :---: | :--- |
| **GB · Gen 1** | **Red**, **Green (JP)**, **Blue**, **Yellow** | ✅ **Ready** | Static AOT C → SDL2 (`gb-recompiled`), full APU audio, BlueOrb pause menu, visual controller blueprint, Fast Forward toggle, 10 save states, Pokémon Bank (12 boxes · 20/box) |
| **GBC · Gen 2** | **Gold**, **Silver**, **Crystal** | ✅ **Ready** | Static AOT C → SDL2 (`gb-recompiled`), full GBC color, APU audio, MBC3 + RTC, BlueOrb pause menu, visual controller blueprint, Fast Forward toggle, Pokémon Bank (14 boxes · 20/box) |
| **3DS · Gen 6** | **Pokémon X**, **Pokémon Y** | ✅ **Ready** | v1.0 & Update 1.5, 4K / Ultrawide, No Outlines (HD), Trade Evos → Level Up, Save Language Sync (`SAV6XY`), GameBanana Mods, Pokémon Bank (31 boxes · 30/box) |
| **3DS · Gen 6** | **Omega Ruby**, **Alpha Sapphire** | ✅ **Ready** | Rev 2 & Update 1.4, 4K / Ultrawide, No Outlines (HD), OR+AS Exclusives, Trade Evos → Level Up, Save Language Sync (`SAV6AO`), GameBanana Mods, Pokémon Bank (31 boxes · 30/box) |
| **3DS · Gen 7** | **Pokémon Sun**, **Pokémon Moon** | ✅ **Ready** | v1.0 & Update 1.1/1.2, 4K / Ultrawide, 60 FPS, No Outlines (HD), Trade Evos → Level Up, Save Language Sync (`SAV7SM`), GameBanana Mods, Pokémon Bank (32 boxes · 30/box) |
| **3DS · Gen 7** | **Ultra Sun**, **Ultra Moon** | ✅ **Ready** | v1.0 & Update 1.2, 4K / Ultrawide, 60 FPS, No Outlines (HD, requires Update 1.2), Trade Evos → Level Up, Save Language Sync (`SAV7USUM`), GameBanana Mods, Pokémon Bank (32 boxes · 30/box) |
| **Pokémon Bank** | **Offline Cross-Gen Storage** | ✅ **Ready** | 100 local Bank boxes across **all 15 titles** (Gen 1/2/6/7), 3DS-style **Hexagonal Stat Radar** (`See Stats`), PK6 ↔ PK7 conversion, backward-transfer conflict resolver & `.bank.bak` backups |
| **GBA / DS · Gen 3–5** | *Ruby → White 2* | 🚧 **WIP** | Shelf entries pinned at the bottom of the library |

---

## Default Hotkeys

Every shortcut can be customized in **Settings → Controllers** (or in-game via `Esc`).

| Key | Action |
| :--- | :--- |
| **`Esc`** / **`F1`** | Open / Close BlueOrb Pause Menu (Game, Video, Audio, Controllers, Cheats, General) |
| **`Tab`** | Toggle Fast Forward On / Off |
| **`F5`** / **`F8`** | Quick Save State / Quick Load State |
| **`F6`** | Cycle Aspect Ratio (`5:3` → `16:9` → `21:9` → `32:9`) |
| **`F7`** | Detach / Re-attach Second Screen Window (3DS) |
| **`F9`** / **`F10`** | Cycle Screen Layout / Swap Top & Bottom Screens (3DS) |
| **`F11`** | Toggle Fullscreen |

---

## FAQ

<details>
<summary><strong>Is BlueOrb an emulator?</strong></summary>

No. BlueOrb uses **static ahead-of-time (AOT) recompilation** — `3dsrecomp` + `zakuro` for 3DS ARM11 titles and `arcanite24/gb-recompiled` for Game Boy / GBC SM83 titles — to translate your legally dumped ROM into native PC machine code once. After that first build, your game runs natively on your CPU and GPU.

</details>

<details>
<summary><strong>Can I transfer Pokémon between Gen 1, Gen 2, Gen 6, and Gen 7?</strong></summary>

Yes! Open **Pokémon Bank** from the launcher to move Pokémon across all 15 supported games (your active Party/Team is never touched). BlueOrb automatically enforces each game's real box capacity (20/box for GB/GBC, 30/box for 3DS), computes authentic 3DS-style stat radar graphs when you click **See Stats**, handles PK6 ↔ PK7 conversion, blocks incompatible species when transferring backward, and keeps `.bank.bak` backups.

</details>

<details>
<summary><strong>Are my saves safe across updates and recompilations?</strong></summary>

Yes. Auto-updates only replace the launcher binary, and both Pokémon Bank and Save Language Sync verify checksums before writing and keep automatic `.bak` backups.

</details>

---

## Building from Source

<details>
<summary><strong>Developer build instructions (macOS, Linux, Windows)</strong></summary>

```bash
# macOS (Makefile)
make install   # Full incremental build + install into /Applications/BlueOrb.app
make fast      # Fast incremental rebuild + install into /Applications/BlueOrb.app
make test      # Run unit tests

# Cross-Platform CLI (builds 100% legal standalone app in dist/)
./blueorb release          # macOS / Linux
.\blueorb.ps1 release      # Windows PowerShell
```

</details>

---

## Credits, Feedback & License

- **Credits**: Built on top of [`3dsrecomp`](https://github.com/fearkov/3dsrecomp) / [`zakuro`](https://github.com/fearkov/zakuro) and [`arcanite24/gb-recompiled`](https://github.com/arcanite24/gb-recompiled) (MIT), with MIT controller artwork by AL2009man.
- **Support & Feedback**: Open an issue on **[GitHub Issues](https://github.com/Louka2b/BlueOrb/issues)**, message **`louka2b`** on Discord, or drop a **Star ⭐** on the repo!
- **License**: Free to use, modify, and share for non-commercial purposes under **[CC BY-NC 4.0](LICENSE)** — **include a link to this repository** and **do not sell or use commercially**.
