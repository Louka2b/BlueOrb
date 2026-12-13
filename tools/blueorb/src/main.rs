mod analyzer;
mod arm_disasm;
mod blz;
mod builder;
mod config;
mod cro;
mod differ;
mod enhancer;
mod icon;
mod rom3ds;
mod sha256;
mod splitter;
mod standalone;
mod toolchain;

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::config::ProjectConfig;
use crate::standalone::{StandaloneOptions, TargetPlatform};

fn print_help() {
    println!(
        "BlueOrb v0.2.0 — Native Static AOT Port & Decompilation for Pokémon Alpha Sapphire
Native targets: macOS (Apple Silicon ARM64 / Intel), Linux (x86_64), Windows (x86_64)

USAGE:
  blueorb <command> [options]

STANDALONE APP & GUI INSTALLER COMMANDS:
  release [--launch]             Builds the 100% legal all-in-one GUI app (ZERO ROM / ZERO terminal):
                                   - macOS   : dist/BlueOrb.app
                                   - Windows : dist/BlueOrb/BlueOrb.exe
                                   - Linux   : dist/BlueOrb/BlueOrb
                                 (First launch asks for your .3ds ROM, recompiles natively, then auto-launches)
  gui, installer [--no-launch]   Builds and opens the GUI Installer (drop .3ds ROM -> builds standalone app)
                                   - macOS   : dist/BlueOrb Installer.app
                                   - Windows : dist/BlueOrb Installer/BlueOrb-Installer.exe
                                   - Linux   : dist/BlueOrb Installer/BlueOrb-Installer
  app [options]                  Builds the pre-linked standalone app bundle in dist/:
                                   - macOS   : dist/Pokemon Alpha Sapphire.app
                                   - Windows : dist/Pokemon Alpha Sapphire/Pokemon Alpha Sapphire.exe
                                   - Linux   : dist/Pokemon Alpha Sapphire/PokemonAlphaSapphire
  play [options]                 Updates the standalone app and launches immediately
    Options for `app` / `play`:
      --ultrawide, --21:9        Enables Hor+ 21:9 Ultrawide 3D rendering
      --super-ultrawide, --32:9  Enables Hor+ 32:9 Super Ultrawide 3D rendering
      --widescreen, --16:9       Enables Hor+ 16:9 Widescreen 3D rendering
      --5:3, --console-aspect    Uses native 5:3 3DS top screen aspect ratio (default)
      --dual-windows             Detaches bottom touch screen into a second window
      --res <1..10>              Internal 3D GPU resolution factor (default: 5 = 1440p, 8 = 4K+)
      --60fps                    Enables 2x game speed patch on startup
      --with-outlines            Keeps original 3DS black outlines (disabled in HD by default)
      --portable                 Copies ROM assets directly into the bundle
      --lang <en|fr|ja|de|es|it> Console system language (default: en)

DECOMPILATION & RECOMPILATION COMMANDS:
  doctor                         Checks ARM toolchain (as, ld, objcopy, clang++/g++)
  setup [--rom <file.3ds>]       Full pipeline: extract -> analyze -> split -> build -> check
  extract [--rom <file.3ds>]     Extracts code.bin (BLZ), ExHeader, ExeFS, and 145 Dll*.cro
  analyze                        Analyzes code.bin + static.crs + 145 Dll*.cro -> config/symbols.txt
  split                          Splits code.bin into GNU ARMv6K ASM units (asm/) + build/ldscript.ld
  build [--rebuild]              Compiles C++ (src/) + ASM (asm/) -> build/code.bin
  check                          Verifies bit-for-bit SHA-256 match of build/code.bin
  pack [--out <rebuilt.3ds>]     Generates LayeredFS mod or rebuilds a .3ds ROM
  progress                       Shows C++ decompilation progress
  inspect <sym_or_addr> [bytes]  Disassembles a function
  diff <sym_or_addr>             Compares original vs C++ instructions
  new-unit <sym_or_addr> <name>  Creates a C++ skeleton in src/<name>.cpp
  cro [module_name]              Lists or inspects the 145 dynamic Dll*.cro modules
"
    );
}

fn find_project_root() -> PathBuf {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("blueorb.toml").exists() {
        return cwd;
    }
    if let Some(parent) = cwd.parent().and_then(|p| p.parent()) {
        if parent.join("blueorb.toml").exists() {
            return parent.to_path_buf();
        }
    }
    cwd
}

fn parse_standalone_opts(args: &[String], root: &Path, cfg: &ProjectConfig) -> Result<StandaloneOptions, String> {
    let mut opts = StandaloneOptions::default_for(root, cfg);
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--rom" if i + 1 < args.len() => {
                opts.rom_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--target" if i + 1 < args.len() => {
                opts.target = TargetPlatform::from_str(&args[i + 1])?;
                i += 2;
            }
            "--res" if i + 1 < args.len() => {
                let r = args[i + 1]
                    .parse::<u32>()
                    .map_err(|_| "Facteur --res invalide (entier de 1 à 10 attendu)".to_string())?;
                opts.resolution_factor = r.clamp(1, 10);
                opts.explicit_display_flags = true;
                i += 2;
            }
            "--ultrawide" | "--21:9" => {
                opts.top_aspect = "wide21x9".into();
                opts.explicit_display_flags = true;
                i += 1;
            }
            "--super-ultrawide" | "--32:9" => {
                opts.top_aspect = "wide32x9".into();
                opts.explicit_display_flags = true;
                i += 1;
            }
            "--widescreen" | "--16:9" => {
                opts.top_aspect = "wide16x9".into();
                opts.explicit_display_flags = true;
                i += 1;
            }
            "--console-aspect" | "--5:3" => {
                opts.top_aspect = "console".into();
                opts.explicit_display_flags = true;
                i += 1;
            }
            "--dual-windows" | "--two-windows" => {
                opts.dual_windows = true;
                opts.explicit_display_flags = true;
                i += 1;
            }
            "--single-window" | "--stacked" => {
                opts.dual_windows = false;
                opts.explicit_display_flags = true;
                i += 1;
            }
            "--60fps" => {
                opts.unlock_60fps = true;
                i += 1;
            }
            "--with-outlines" | "--outlines" => {
                opts.no_outlines = false;
                i += 1;
            }
            "--portable" => {
                opts.portable_copy = true;
                i += 1;
            }
            "--rebuild" | "-f" => {
                opts.force_recomp = true;
                i += 1;
            }
            "--windowed" | "-w" => {
                opts.windowed = true;
                i += 1;
            }
            "--lang" if i + 1 < args.len() => {
                opts.language = match args[i + 1].to_lowercase().as_str() {
                    "ja" | "jp" => 0,
                    "en" => 1,
                    "fr" => 2,
                    "de" => 3,
                    "it" => 4,
                    "es" => 5,
                    _ => 1,
                };
                i += 2;
            }
            _ => i += 1,
        }
    }
    Ok(opts)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" || args[0] == "help" {
        print_help();
        return Ok(());
    }

    let root = find_project_root();
    let cfg = ProjectConfig::load(&root.join("blueorb.toml"))?;
    let baserom_dir = root.join("baserom");
    let config_dir = root.join("config");
    let asm_dir = root.join("asm");
    let build_dir = root.join("build");

    match args[0].as_str() {
        "release" | "legal-app" => {
            let launch = args.iter().any(|a| a == "--launch" || a == "--open");
            standalone::build_clean_legal_app(&root, launch)?;
        }
        "gui" | "installer" => {
            let launch = !args.iter().any(|a| a == "--no-launch" || a == "--build-only");
            standalone::build_and_launch_gui_installer(&root, launch)?;
        }
        "app" | "standalone" => {
            let opts = parse_standalone_opts(&args, &root, &cfg)?;
            standalone::build_standalone_app(&root, &cfg, &opts)?;
        }
        "play" | "run" => {
            let opts = parse_standalone_opts(&args, &root, &cfg)?;
            let bundle = standalone::build_standalone_app(&root, &cfg, &opts)?;
            if opts.target != TargetPlatform::host() {
                return Err(format!(
                    "Le package {} a été généré, mais ne peut être lancé que sur {}.",
                    bundle.display(),
                    opts.target.label()
                ));
            }
            standalone::launch_standalone_app(&bundle, opts.target, &opts)?;
        }
        "doctor" => {
            toolchain::run_doctor(
                &cfg.clang_cxx,
                &cfg.gcc_cxx,
                &cfg.armcc_cxx,
                &cfg.assembler,
                &cfg.linker,
                &cfg.objcopy,
                &cfg.objdump,
            )?;
        }
        "extract" => {
            let mut rom_path = root.join(&cfg.default_rom);
            let mut all_romfs = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--rom" if i + 1 < args.len() => {
                        rom_path = PathBuf::from(&args[i + 1]);
                        i += 2;
                    }
                    "--all-romfs" => {
                        all_romfs = true;
                        i += 1;
                    }
                    other if !other.starts_with('-') => {
                        rom_path = PathBuf::from(other);
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            rom3ds::extract_rom(&rom_path, &baserom_dir, &cfg, all_romfs)?;
        }
        "analyze" => {
            analyzer::analyze_baserom(&baserom_dir, &config_dir, &cfg)?;
        }
        "split" => {
            if !config_dir.join("symbols.txt").exists() {
                analyzer::analyze_baserom(&baserom_dir, &config_dir, &cfg)?;
            }
            splitter::split_baserom(&baserom_dir, &config_dir, &asm_dir, &build_dir, &cfg)?;
        }
        "build" => {
            let force = args.iter().any(|a| a == "--rebuild" || a == "-f");
            let matched = builder::build_project(&root, &cfg, force)?;
            if !matched && args.iter().any(|a| a == "--strict") {
                return Err("Le binaire généré ne correspond pas à 100% à la ROM originale.".into());
            }
        }
        "check" => {
            let syms = differ::merged_symbols(&root);
            let matched = builder::check_matching(&root, &cfg, &syms)?;
            if !matched {
                return Err("Échec de la vérification SHA-256 (NON-MATCHING).".into());
            }
        }
        "patch-sdk" => {
            // Debug : applique uniquement les patchs BlueOrb sur un dossier SDK existant
            // (contenant 3dsrecomp/ et zakuro/), sans recompilation ni build.
            let sdk = args.get(1).map(PathBuf::from).unwrap_or_else(|| root.join("build").join("recomp_sdk"));
            let recomp = sdk.join("3dsrecomp");
            let zakuro = sdk.join("zakuro");
            if !zakuro.join("crates").join("zakuro").join("src").join("settings.rs").exists() {
                return Err(format!("Dossier zakuro introuvable dans '{}'.", sdk.display()));
            }
            println!("Patchs BlueOrb sur '{}' ...", sdk.display());
            enhancer::apply_sdk_enhancements(&recomp, &zakuro)?;
            println!("Patchs appliqués avec succès.");
        }
        "setup" => {
            let mut rom_path = root.join(&cfg.default_rom);
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--rom" && i + 1 < args.len() {
                    rom_path = PathBuf::from(&args[i + 1]);
                    i += 2;
                } else {
                    i += 1;
                }
            }
            println!("=== [1/4] Extraction de la ROM 3DS ===");
            rom3ds::extract_rom(&rom_path, &baserom_dir, &cfg, false)?;
            println!("\n=== [2/4] Analyse des symboles & des 145 modules CRO ===");
            analyzer::analyze_baserom(&baserom_dir, &config_dir, &cfg)?;
            println!("\n=== [3/4] Découpage ASM GNU ARMv6K & Liaison C++ ===");
            splitter::split_baserom(&baserom_dir, &config_dir, &asm_dir, &build_dir, &cfg)?;
            println!("\n=== [4/4] Compilation parallèle & Vérification SHA-256 ===");
            let matched = builder::build_project(&root, &cfg, true)?;
            if !matched {
                return Err("Le pipeline initial n'a pas produit un binaire 100% identique.".into());
            }
        }
        "pack" => {
            let mut orig_rom = root.join(&cfg.default_rom);
            let mut out_rom: Option<PathBuf> = Some(build_dir.join("Pokemon_Alpha_Sapphire_rebuilt.3ds"));
            let mut compress = true;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--rom" if i + 1 < args.len() => {
                        orig_rom = PathBuf::from(&args[i + 1]);
                        i += 2;
                    }
                    "--out" if i + 1 < args.len() => {
                        out_rom = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    "--layeredfs-only" => {
                        out_rom = None;
                        i += 1;
                    }
                    "--uncompressed" => {
                        compress = false;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let code_bin_path = build_dir.join("code.bin");
            if !code_bin_path.exists() {
                builder::build_project(&root, &cfg, false)?;
            }
            rom3ds::pack_rom(
                &code_bin_path,
                &baserom_dir,
                &orig_rom,
                out_rom.as_deref(),
                &build_dir,
                &cfg,
                compress,
            )?;
        }
        "inspect" => {
            if args.len() < 2 {
                return Err("Usage : blueorb inspect <nom_symbole_ou_adresse> [taille_octets]".into());
            }
            let len_opt = args.get(2).and_then(|s| config::parse_u32(s));
            differ::inspect_function(&root, &cfg, &args[1], len_opt)?;
        }
        "diff" => {
            if args.len() < 2 {
                return Err("Usage : blueorb diff <nom_symbole_ou_adresse>".into());
            }
            differ::diff_function(&root, &cfg, &args[1])?;
        }
        "new-unit" => {
            if args.len() < 3 {
                return Err("Usage : blueorb new-unit <nom_symbole_ou_adresse> <nom_fichier_cpp>".into());
            }
            differ::create_new_cpp_unit(&root, &cfg, &args[1], &args[2])?;
        }
        "progress" => {
            differ::show_progress(&root, &cfg)?;
        }
        "cro" | "cro-info" | "cro-list" => {
            differ::inspect_cro(&root, args.get(1).map(|s| s.as_str()))?;
        }
        other => {
            return Err(format!(
                "Commande inconnue '{}'. Lancez `blueorb --help` pour voir les commandes.",
                other
            ));
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    let _ = Path::new(".");
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("\n[erreur] {}", msg);
            ExitCode::FAILURE
        }
    }
}
