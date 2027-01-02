# Modified engine

Full source of the two engines this fork builds, already patched:

| Folder | Upstream | Base commit | License |
| :--- | :--- | :--- | :--- |
| `zakuro` | https://github.com/fearkov/zakuro | `aae20bf` | MIT (`zakuro/LICENSE`) |
| `3dsrecomp` | https://github.com/fearkov/3dsrecomp | `b06b833` | MIT (`3dsrecomp/LICENSE`) |

Both carry BlueOrb's patches (CC BY-NC 4.0, see `../LICENSE`) plus this fork's changes.

## Build

Needs Rust 1.95 or newer.

```bash
cd engine/zakuro
cargo build --release -p zakuro --bin zakuro
```

The program is `target/release/zakuro`. `cargo test --release -p zakuro -p zakuro-core -p zakuro-gpu --lib` runs the tests.
The upstream `blueorb` scripts at the top of the repository build the original BlueOrb, **not** this fork.

## Where things are

- `zakuro/crates/zakuro/src/coop.rs`: the room, seeing the partner, going to them
- `zakuro/crates/zakuro-core/src/combate.rs`: both players in the same battle
- `zakuro/crates/zakuro-core/src/personajes.rs`: characters, and the partner as a person of the map
- `zakuro/crates/zakuro/src/personajes_crear.rs`: makes the models and portraits of the characters from the player's own dump, on the first start
- `zakuro/crates/zakuro/src/menu.rs`: the F1 menu
- `zakuro/crates/zakuro/src/texturas.rs`: texture packs
- `zakuro/crates/zakuro-gpu/src/interpolation.rs`: 60 / 120 / 180 pictures a second
