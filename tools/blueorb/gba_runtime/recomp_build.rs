//! Reserve an 8 MiB main-thread stack on Windows (matching macOS/Linux defaults)
//! so deeply nested recompiled GBA functions never hit STATUS_STACK_OVERFLOW.
fn main() {
    let windows = std::env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|f| f == "windows");
    if windows {
        let stack: u64 = 8 << 20;
        match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
            Ok("msvc") => println!("cargo:rustc-link-arg-bins=/STACK:{stack}"),
            _ => println!("cargo:rustc-link-arg-bins=-Wl,--stack,{stack}"),
        }
    }
}
