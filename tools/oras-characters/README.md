# Extra characters for the co-op mode

**You do not need this to play.** The game now makes these models by itself on the first start
(`engine/zakuro/crates/zakuro/src/personajes_crear.rs`). The scripts stay as the reference it was written from.

These scripts read **your own** decrypted Alpha Sapphire dump (Europe, Rev 2) and build the Steven and N
models the character picker uses. No model, texture or portrait from the game is in this repository.

```bash
pip install pillow numpy
export ORAS_ROM="/path/to/your/Alpha Sapphire.3ds"        # PowerShell: $env:ORAS_ROM = "..."
python personajes.py "<data folder>/mods/000400000011C500/romfs"
python retratos.py     # optional: portraits for the picker, replaces the placeholders before building
```

Do not commit or share what they write: it is made of the game's own data.
