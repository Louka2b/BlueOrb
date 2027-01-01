//! the main thread runs the game's code, its stack is 8 MiB on Linux and only 1 MiB on Windows unless the program asks for more

fn main() {
    let windows = std::env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|family| family == "windows");
    if windows {
        let stack = 8 << 20;
        match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
            Ok("msvc") => println!("cargo:rustc-link-arg-bins=/STACK:{stack}"),
            _ => println!("cargo:rustc-link-arg-bins=-Wl,--stack,{stack}"),
        }
    }

    // BLUEORB_WIN_ICON
    if windows && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest_dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
        let ico = manifest_dir.join("AppIcon.ico");
        println!("cargo:rerun-if-changed={}", ico.display());
        if ico.is_file() {
            if let Ok(out_dir) = std::env::var("OUT_DIR") {
                let out = std::path::PathBuf::from(out_dir);
                let rc_file = out.join("blueorb_icon.rc");
                let res_file = out.join("blueorb_icon.res");
                let ico_escaped = ico.display().to_string().replace('\\', "/");
                let _ = std::fs::write(&rc_file, format!("1 ICON \"{ico_escaped}\"\n"));
                let try_llvm_rc = |bin: &str| {
                    std::process::Command::new(bin)
                        .args(["/FO"])
                        .arg(&res_file)
                        .arg(&rc_file)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                };
                let compiled = try_llvm_rc("llvm-rc")
                    || try_llvm_rc("C:/Program Files/LLVM/bin/llvm-rc.exe")
                    || std::process::Command::new("rc")
                        .args(["/nologo", "/fo"])
                        .arg(&res_file)
                        .arg(&rc_file)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                if compiled && res_file.is_file() {
                    println!("cargo:rustc-link-arg-bins={}", res_file.display());
                }
            }
        }
    }

    // BLUEORB_EMBED_GBRECOMP
    println!("cargo:rerun-if-env-changed=BLUEORB_EMBED_GBRECOMP_ZIP");
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        let dest = std::path::PathBuf::from(out_dir).join("embedded_gbrecomp.zip");
        let mut embedded = false;
        if let Ok(zip_path) = std::env::var("BLUEORB_EMBED_GBRECOMP_ZIP") {
            let src = std::path::PathBuf::from(zip_path.trim());
            if src.is_file() {
                println!("cargo:rerun-if-changed={}", src.display());
                if std::fs::copy(&src, &dest).is_ok() {
                    embedded = true;
                }
            }
        }
        if !embedded {
            let _ = std::fs::write(&dest, &[]);
        }
    }

    // BLUEORB_EMBED_GBARECOMP
    println!("cargo:rerun-if-env-changed=BLUEORB_EMBED_GBARECOMP_ZIP");
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        let dest = std::path::PathBuf::from(out_dir).join("embedded_gbarecomp.zip");
        let mut embedded = false;
        if let Ok(zip_path) = std::env::var("BLUEORB_EMBED_GBARECOMP_ZIP") {
            let src = std::path::PathBuf::from(zip_path.trim());
            if src.is_file() {
                println!("cargo:rerun-if-changed={}", src.display());
                if std::fs::copy(&src, &dest).is_ok() {
                    embedded = true;
                }
            }
        }
        if !embedded {
            let _ = std::fs::write(&dest, &[]);
        }
    }
}
