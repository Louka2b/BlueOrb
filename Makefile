.PHONY: all build fast install test clean-cache

BLUEORB_BIN := tools/blueorb/target/release/blueorb
ZAKURO_DIR := build/recomp_sdk/zakuro
ZAKURO_SRC := $(ZAKURO_DIR)/crates/zakuro/src
APP_DIST := dist/BlueOrb.app
APP_INSTALL := /Applications/BlueOrb.app

all: install

# Build incremental complet (conserve build/recomp_sdk/zakuro/target, ne recompile que le necessaire)
build:
	cargo build --release --manifest-path tools/blueorb/Cargo.toml
	./$(BLUEORB_BIN) release

# Fast UI/module rebuild (~10s): copie uniquement les modules modifies et recompile zakuro incrementalement
fast:
	mkdir -p $(ZAKURO_SRC)/controllers
	cp tools/blueorb/src/controllers/*.png $(ZAKURO_SRC)/controllers/
	cp tools/blueorb/src/zakuro_controller_ui.rs $(ZAKURO_SRC)/controller_ui.rs
	cp tools/blueorb/src/zakuro_rom_mods.rs $(ZAKURO_SRC)/rom_mods.rs
	cp tools/blueorb/src/zakuro_steam_controller.rs $(ZAKURO_SRC)/steam_controller.rs
	cp tools/blueorb/src/zakuro_macos_gc.rs $(ZAKURO_SRC)/macos_gc.rs
	cp tools/blueorb/src/zakuro_discord.rs $(ZAKURO_SRC)/discord.rs
	cp tools/blueorb/src/zakuro_updater.rs $(ZAKURO_SRC)/updater.rs
	cp tools/blueorb/src/zakuro_prepare.rs $(ZAKURO_SRC)/prepare.rs
	cargo build --release --manifest-path $(ZAKURO_DIR)/Cargo.toml --bin zakuro
	cp $(ZAKURO_DIR)/target/release/zakuro $(APP_DIST)/Contents/MacOS/BlueOrb
	xattr -cr $(APP_DIST)
	codesign --force --deep --sign - $(APP_DIST)
	rm -rf "$(APP_INSTALL)"
	ditto "$(APP_DIST)" "$(APP_INSTALL)"

# Build incremental + installation dans /Applications/BlueOrb.app
install: build
	rm -rf "$(APP_INSTALL)"
	ditto "$(APP_DIST)" "$(APP_INSTALL)"
	shasum -a 256 "$(APP_DIST)/Contents/MacOS/BlueOrb" "$(APP_INSTALL)/Contents/MacOS/BlueOrb"

# Tests unitaires (zakuro)
test:
	cargo test --manifest-path $(ZAKURO_DIR)/Cargo.toml -p zakuro --lib

# Nettoie les artefacts de build locaux sans toucher aux sauvegardes
clean-cache:
	rm -rf dist/BlueOrb.app build/recomp_sdk/zakuro/target/release/zakuro
