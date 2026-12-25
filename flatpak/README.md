# Submitting BlueOrb to Flathub (Fedora, Steam Deck, GNOME Software, Discover)

All Flathub manifest, desktop entry, icon, and AppStream metainfo files are ready in this folder (`io.github.louka2b.BlueOrb`).

## 1. Local test (optional)

```bash
flatpak install flathub org.freedesktop.Platform//24.08 org.freedesktop.Sdk//24.08
flatpak-builder --force-clean --user --install-deps-from=flathub --install build-flatpak flatpak/io.github.louka2b.BlueOrb.yml
flatpak run io.github.louka2b.BlueOrb
```

## 2. Submit to Flathub

1. Fork **[https://github.com/flathub/flathub](https://github.com/flathub/flathub)** on GitHub (important: uncheck *"Copy the `master` branch only"* so the `new-pr` branch is included).
2. Create a branch from `new-pr`:
   ```bash
   git clone --branch new-pr git@github.com:Louka2b/flathub.git
   cd flathub
   git checkout -b io.github.louka2b.BlueOrb
   ```
3. Copy the files from `flatpak/` into the root of your `flathub` fork:
   - `io.github.louka2b.BlueOrb.yml`
   - `io.github.louka2b.BlueOrb.metainfo.xml`
   - `io.github.louka2b.BlueOrb.desktop`
   - `io.github.louka2b.BlueOrb.png`
4. Commit, push, and open a Pull Request against **`flathub/flathub`** targeting branch **`new-pr`**.
5. Once merged, Flathub's `flathubbot` will automatically detect every new BlueOrb GitHub Release via `x-checker-data` and keep Fedora / Steam Deck users up to date!
