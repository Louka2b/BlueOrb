#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
fn main() {
    #[cfg(target_os = "macos")]
    blueorb_offer_move_to_applications();
    zakuro::run(None);
}

// BLUEORB_MOVE_TO_APPLICATIONS
/// On first launch outside /Applications, offers to install the bundle there (like most Mac apps do).
#[cfg(target_os = "macos")]
fn blueorb_offer_move_to_applications() {
    use std::path::{Path, PathBuf};

    if std::env::var_os("CI").is_some()
        || std::env::var_os("RECOMPLAUNCHER").is_some()
        || std::env::args().skip(1).any(|a| a.starts_with('-'))
    {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    // .../BlueOrb.app/Contents/MacOS/BlueOrb
    let Some(bundle) = exe.ancestors().nth(3).map(Path::to_path_buf) else { return };
    if bundle.extension().and_then(|e| e.to_str()) != Some("app") {
        return;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if bundle.starts_with("/Applications") || bundle.starts_with(home.join("Applications")) {
        return;
    }
    let stamp_dir = home.join("Library/Application Support/BlueOrb");
    let stamp = stamp_dir.join(".skip_move_to_applications");
    if stamp.exists() {
        return;
    }

    let answer = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Info)
        .set_title("Move to Applications folder?")
        .set_description(
            "BlueOrb is not in your Applications folder.\n\nMove it there now so it appears in Launchpad and Spotlight?",
        )
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    if answer != rfd::MessageDialogResult::Yes {
        let _ = std::fs::create_dir_all(&stamp_dir);
        let _ = std::fs::write(&stamp, b"1");
        return;
    }

    let name = bundle.file_name().map(|n| n.to_os_string()).unwrap_or_else(|| "BlueOrb.app".into());
    let copy_to = |dir: &Path| -> Option<PathBuf> {
        let dest = dir.join(&name);
        if dest.exists() && std::fs::remove_dir_all(&dest).is_err() {
            return None;
        }
        let ok = std::process::Command::new("/usr/bin/ditto")
            .arg(&bundle)
            .arg(&dest)
            .status()
            .is_ok_and(|s| s.success());
        ok.then_some(dest)
    };
    let user_apps = home.join("Applications");
    let dest = copy_to(Path::new("/Applications")).or_else(|| {
        let _ = std::fs::create_dir_all(&user_apps);
        copy_to(&user_apps)
    });
    let Some(dest) = dest else {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Could not move BlueOrb")
            .set_description("BlueOrb could not be copied to your Applications folder. You can drag it there manually.")
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        return;
    };

    // a quarantined copy launched from a randomized read-only path can't be deleted, leave it alone
    if !bundle.to_string_lossy().contains("/AppTranslocation/") {
        let _ = std::fs::remove_dir_all(&bundle);
    }
    if std::process::Command::new("/usr/bin/open").arg("-n").arg(&dest).spawn().is_ok() {
        std::process::exit(0);
    }
}
