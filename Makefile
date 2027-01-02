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
	cp tools/blueorb/src/blueorb_controller_ui.rs $(ZAKURO_SRC)/controller_ui.rs
	cp tools/blueorb/src/blueorb_rom_mods.rs $(ZAKURO_SRC)/rom_mods.rs
	cp tools/blueorb/src/blueorb_steam_controller.rs $(ZAKURO_SRC)/steam_controller.rs
	cp tools/blueorb/src/blueorb_macos_gc.rs $(ZAKURO_SRC)/macos_gc.rs
	cp tools/blueorb/src/blueorb_discord.rs $(ZAKURO_SRC)/discord.rs
	cp tools/blueorb/src/blueorb_updater.rs $(ZAKURO_SRC)/updater.rs
	cp tools/blueorb/src/blueorb_prepare.rs $(ZAKURO_SRC)/prepare.rs
	cp tools/blueorb/src/blueorb_launcher_ui.rs $(ZAKURO_SRC)/launcher_ui.rs
	cp tools/blueorb/src/blueorb_pokebank.rs $(ZAKURO_SRC)/pokebank.rs
	cp tools/blueorb/src/blueorb_gb3d.rs $(ZAKURO_SRC)/gb3d.rs
	cp tools/blueorb/src/blueorb_gb_recomp.rs $(ZAKURO_SRC)/gb_recomp.rs
	cp tools/blueorb/src/blueorb_gba_recomp.rs $(ZAKURO_SRC)/gba_recomp.rs
	cp tools/blueorb/src/blueorb_nds_recomp.rs $(ZAKURO_SRC)/nds_recomp.rs
	cargo build --release --manifest-path $(ZAKURO_DIR)/Cargo.toml --bin zakuro
	cp $(ZAKURO_DIR)/target/release/zakuro $(APP_DIST)/Contents/MacOS/BlueOrb
	mkdir -p $(APP_DIST)/Contents/Resources/gbrecomp
	if [ -f build/recomp_sdk/gb-recompiled/build/bin/gbrecomp ]; then \
		if [ -f tools/blueorb/gb_runtime/platform_sdl.cpp ]; then \
			cp tools/blueorb/gb_runtime/platform_sdl.cpp build/recomp_sdk/gb-recompiled/runtime/src/platform_sdl.cpp; \
		fi; \
		if [ -f tools/blueorb/gb_runtime/sgb.h ]; then \
			cp tools/blueorb/gb_runtime/sgb.h build/recomp_sdk/gb-recompiled/runtime/include/sgb.h; \
			cp tools/blueorb/gb_runtime/sgb.c build/recomp_sdk/gb-recompiled/runtime/src/sgb.c; \
			cp tools/blueorb/gb_runtime/gbrt.c build/recomp_sdk/gb-recompiled/runtime/src/gbrt.c; \
			cp tools/blueorb/gb_runtime/ppu.c build/recomp_sdk/gb-recompiled/runtime/src/ppu.c; \
		fi; \
		cp build/recomp_sdk/gb-recompiled/build/bin/gbrecomp $(APP_DIST)/Contents/Resources/gbrecomp/gbrecomp; \
		rm -rf $(APP_DIST)/Contents/Resources/gbrecomp/runtime; \
		cp -R build/recomp_sdk/gb-recompiled/runtime $(APP_DIST)/Contents/Resources/gbrecomp/runtime; \
		if [ -d /opt/homebrew/opt/sdl2/include ] && [ -f /opt/homebrew/opt/sdl2/lib/libSDL2-2.0.0.dylib ]; then \
			rm -rf $(APP_DIST)/Contents/Resources/gbrecomp/sdl2; \
			mkdir -p $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/include $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib; \
			cp -R /opt/homebrew/opt/sdl2/include/* $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/include/; \
			cp /opt/homebrew/opt/sdl2/lib/libSDL2-2.0.0.dylib $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL2-2.0.0.dylib; \
			chmod u+w $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL2-2.0.0.dylib; \
			codesign --remove-signature $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL2-2.0.0.dylib 2>/dev/null || true; \
			install_name_tool -id "@rpath/libSDL2-2.0.0.dylib" $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL2-2.0.0.dylib; \
			codesign --force --sign - $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL2-2.0.0.dylib; \
			ln -sf libSDL2-2.0.0.dylib $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL2.dylib; \
			if [ -f /opt/homebrew/opt/sdl3/lib/libSDL3.0.dylib ]; then \
				cp /opt/homebrew/opt/sdl3/lib/libSDL3.0.dylib $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL3.0.dylib; \
				chmod u+w $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL3.0.dylib; \
				codesign --remove-signature $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL3.0.dylib 2>/dev/null || true; \
				install_name_tool -id "@rpath/libSDL3.0.dylib" $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL3.0.dylib; \
				codesign --force --sign - $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL3.0.dylib; \
				ln -sf libSDL3.0.dylib $(APP_DIST)/Contents/Resources/gbrecomp/sdl2/lib/libSDL3.dylib; \
			fi; \
		fi; \
	fi
	mkdir -p $(APP_DIST)/Contents/Resources/gbarecomp
	if [ -f build/recomp_sdk/gba-recomp/target/release/recomp ]; then \
		cp build/recomp_sdk/gba-recomp/target/release/recomp $(APP_DIST)/Contents/Resources/gbarecomp/recomp; \
		chmod +x $(APP_DIST)/Contents/Resources/gbarecomp/recomp; \
		if [ -f build/recomp_sdk/gba-recomp/gamedb.sqlite ]; then \
			cp build/recomp_sdk/gba-recomp/gamedb.sqlite $(APP_DIST)/Contents/Resources/gbarecomp/gamedb.sqlite; \
		fi; \
	fi
	mkdir -p $(APP_DIST)/Contents/Resources/ndsrecomp
	if [ -f build/recomp_sdk/ndsrecomp/build-runner-rel/nds_runner ]; then \
		cp build/recomp_sdk/ndsrecomp/build-runner-rel/nds_runner $(APP_DIST)/Contents/Resources/ndsrecomp/nds_runner; \
		chmod +x $(APP_DIST)/Contents/Resources/ndsrecomp/nds_runner; \
		codesign --remove-signature $(APP_DIST)/Contents/Resources/ndsrecomp/nds_runner 2>/dev/null || true; \
		SDL2_DEP=$$(otool -L $(APP_DIST)/Contents/Resources/ndsrecomp/nds_runner | awk '/libSDL2/{print $$1; exit}'); \
		if [ -n "$$SDL2_DEP" ]; then \
			install_name_tool -change "$$SDL2_DEP" "@executable_path/../gbrecomp/sdl2/lib/libSDL2-2.0.0.dylib" $(APP_DIST)/Contents/Resources/ndsrecomp/nds_runner; \
		fi; \
		codesign --force --sign - $(APP_DIST)/Contents/Resources/ndsrecomp/nds_runner; \
		if [ -f build/recomp_sdk/ndsrecomp/LICENSE-GPL ]; then \
			cp build/recomp_sdk/ndsrecomp/LICENSE-GPL $(APP_DIST)/Contents/Resources/ndsrecomp/LICENSE-GPL; \
		fi; \
		mkdir -p $(APP_DIST)/Contents/Resources/ndsrecomp/controllers; \
		cp tools/blueorb/src/controllers/*.png $(APP_DIST)/Contents/Resources/ndsrecomp/controllers/; \
	fi
	find $(APP_DIST) -name ".DS_Store" -delete
	xattr -cr $(APP_DIST)
	codesign --force --deep --sign - $(APP_DIST) 2>/dev/null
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
