//! the log the app keeps in a file next to the saves, plus what a report on a game needs, put together to copy

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use zakuro_core::System;

/// the lines a report takes from the end of the log
const REPORT_LINES: usize = 40;
/// the lines kept for one, and for the file till it's open
const KEPT: usize = 400;

struct Sink {
    file: Option<File>,
    recent: VecDeque<String>,
    /// the GPU the screen is drawn on, kept when the presenter says, it's long gone from the recent lines by the time a report is wanted
    gpu: Option<String>,
}

impl Sink {
    fn keep(&mut self, line: String) {
        if self.recent.len() == KEPT {
            self.recent.pop_front();
        }
        self.recent.push_back(line);
    }
}

static SINK: Mutex<Sink> = Mutex::new(Sink { file: None, recent: VecDeque::new(), gpu: None });

/// the log as the terminal shows it, written to the file and kept for a report too
struct Logger {
    terminal: env_logger::Logger,
    started: Instant,
}

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        self.terminal.enabled(metadata)
    }

    fn log(&self, record: &log::Record) {
        if !self.terminal.matches(record) {
            return;
        }
        self.terminal.log(record);
        let elapsed = self.started.elapsed().as_secs_f64();
        let line = format!("[{elapsed:9.3} {:<5} {}] {}", record.level(), record.target(), record.args());
        let gpu = record.target().starts_with("zakuro_gpu::backend").then(|| device(&record.args().to_string())).flatten();
        let mut sink = SINK.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(file) = &mut sink.file {
            let _ = writeln!(file, "{line}");
        }
        if gpu.is_some() {
            sink.gpu = gpu;
        }
        sink.keep(line);
    }

    fn flush(&self) {
        self.terminal.flush();
        if let Some(file) = &mut SINK.lock().unwrap_or_else(PoisonError::into_inner).file {
            let _ = file.flush();
        }
    }
}

/// logs what RUST_LOG asks for (info and up w/o it) and puts a panic in the file too, the terminal shows it like always
/// Cranelift's JIT logs each shader it compiles whole at info, MBs of it, only RUST_LOG brings that back
pub fn init() {
    let terminal = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,cranelift_jit=warn")).build();
    let level = terminal.filter();
    let started = Instant::now();
    if log::set_boxed_logger(Box::new(Logger { terminal, started })).is_ok() {
        log::set_max_level(level);
    }
    let shown = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let line = format!(
            "[{:9.3} PANIC] thread '{}' {}",
            started.elapsed().as_secs_f64(),
            thread.name().unwrap_or("<unnamed>"),
            info.to_string().replace('\n', " ")
        );
        // where it came from, for the file only
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let mut sink = SINK.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(file) = &mut sink.file {
            let _ = writeln!(file, "{line}\n{backtrace}");
        }
        sink.keep(line);
        drop(sink);
        shown(info);
    }));
    install_windows_crash_logger();
}

// BLUEORB_WIN_CRASH_LOG_V1
// BLUEORB_FULL_DIAGNOSTICS_V1
#[cfg(unix)]
static CRASH_LOG_FD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

#[cfg(windows)]
fn install_windows_crash_logger() {
    #[repr(C)]
    struct ExceptionRecord { code: u32, flags: u32, next: *const ExceptionRecord, address: *const std::ffi::c_void, num_params: u32, params: [usize; 15] }
    #[repr(C)]
    struct ExceptionPointers { record: *const ExceptionRecord, _context: *const std::ffi::c_void }
    unsafe extern "system" { fn SetUnhandledExceptionFilter(filter: Option<unsafe extern "system" fn(*const ExceptionPointers) -> i32>) -> *const std::ffi::c_void; }
    unsafe extern "system" fn handler(ep: *const ExceptionPointers) -> i32 {
        if !ep.is_null() {
            let rec = unsafe { (*ep).record };
            if !rec.is_null() {
                let (code, addr, nparams, p0, p1) = unsafe { ((*rec).code, (*rec).address as usize, (*rec).num_params, (*rec).params[0], (*rec).params[1]) };
                let kind = match code { 0xC0000005 => "ACCESS_VIOLATION", 0xC00000FD => "STACK_OVERFLOW", 0xC000001D => "ILLEGAL_INSTRUCTION", 0xC0000094 => "INT_DIVIDE_BY_ZERO", 0xC0000096 => "PRIV_INSTRUCTION", 0x80000003 => "BREAKPOINT", 0xC0000409 => "STACK_BUFFER_OVERRUN", _ => "UNKNOWN_EXCEPTION" };
                let detail = if code == 0xC0000005 && nparams >= 2 { let op = match p0 { 0 => "READ", 1 => "WRITE", 8 => "DEP_EXEC", _ => "ACCESS" }; format!(" ({op} at mem 0x{p1:016X})") } else { String::new() };
                let line = format!("[CRASH] unhandled Windows exception {kind} (0x{code:08X}) at IP 0x{addr:016X}{detail}");
                if let Ok(mut sink) = SINK.try_lock() { if let Some(file) = &mut sink.file { let _ = writeln!(file, "{line}"); let _ = file.flush(); } }
                eprintln!("{line}");
            }
        }
        0
    }
    unsafe { SetUnhandledExceptionFilter(Some(handler)); }
}

#[cfg(unix)]
fn install_windows_crash_logger() {
    unsafe extern "C" { fn signal(sig: i32, handler: usize) -> usize; fn write(fd: i32, buf: *const std::ffi::c_void, count: usize) -> isize; fn _exit(status: i32) -> !; }
    extern "C" fn unix_crash_handler(sig: i32) {
        let fd = CRASH_LOG_FD.load(std::sync::atomic::Ordering::Relaxed);
        let msg: &[u8] = match sig { 11 => b"\n[CRASH] fatal signal 11 (SIGSEGV)\n", 10 | 7 => b"\n[CRASH] fatal signal (SIGBUS)\n", 4 => b"\n[CRASH] fatal signal 4 (SIGILL)\n", 6 => b"\n[CRASH] fatal signal 6 (SIGABRT)\n", 8 => b"\n[CRASH] fatal signal 8 (SIGFPE)\n", _ => b"\n[CRASH] fatal signal\n" };
        if fd >= 0 { unsafe { let _ = write(fd, msg.as_ptr().cast(), msg.len()); } }
        unsafe { let _ = write(2, msg.as_ptr().cast(), msg.len()); _exit(128 + sig); }
    }
    let h = unix_crash_handler as *const () as usize;
    unsafe { for &sig in &[11i32, 4, 6, 8] { signal(sig, h); } #[cfg(target_os = "macos")] signal(10, h); #[cfg(target_os = "linux")] signal(7, h); }
}

#[cfg(not(any(windows, unix)))]
fn install_windows_crash_logger() {}

/// the GPU a presenter's line names, Vulkan on the device, or OpenGL in its version on the renderer, w/ which of the two
fn device(message: &str) -> Option<String> {
    if let Some(rest) = message.strip_prefix("Vulkan on ") {
        return Some(format!("{} (Vulkan)", rest.split(',').next().unwrap_or(rest)));
    }
    let (_, renderer) = message.strip_prefix("OpenGL ")?.split_once(" on ")?;
    Some(format!("{renderer} (OpenGL)"))
}

/// writes the log to zakuro.log in the data folder from now on, starting w/ what was logged b4, the last run's stays as zakuro.previous.log
pub fn to_file(dir: &Path) {
    let path = dir.join("blue_orb.log");
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::rename(&path, dir.join("blue_orb.previous.log"));
    let Ok(mut file) = File::create(&path) else { return };
    #[cfg(unix)] { use std::os::unix::io::AsRawFd; CRASH_LOG_FD.store(file.as_raw_fd(), std::sync::atomic::Ordering::Relaxed); }
    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "<unknown>".into());
    let args: Vec<String> = std::env::args().collect();
    let steam_id = std::env::var("SteamGameId").unwrap_or_else(|_| "none".into());
    let steam_ov = std::env::var("SteamOverlayGameId").unwrap_or_else(|_| "none".into());
    let rl_data = std::env::var("RECOMPLAUNCHER_DATA").unwrap_or_else(|_| "none".into());
    let _ = writeln!(file, "=== BlueOrb Diagnostic Log ===\nversion: BlueOrb (core {}) | os={} arch={} cpus={}\nexe: {}\ndata_dir: {}\nargs: {:?}\nenv: SteamGameId={} SteamOverlayGameId={} RECOMPLAUNCHER_DATA={}\n==============================", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH, cpus, exe, dir.display(), args, steam_id, steam_ov, rl_data);
    let mut sink = SINK.lock().unwrap_or_else(PoisonError::into_inner);
    for line in &sink.recent { let _ = writeln!(file, "{line}"); }
    let _ = file.flush();
    sink.file = Some(file);
}

/// a report on a game, the fields the report channel asks for (the ones only the player knows left to fill in), then the end of the log
pub fn text(name: &str, system: &System) -> String {
    let (recent, gpu) = {
        let sink = SINK.lock().unwrap_or_else(PoisonError::into_inner);
        (sink.recent.iter().cloned().collect::<Vec<_>>(), sink.gpu.clone().unwrap_or_else(|| "unknown".into()))
    };
    let title = system.title.as_ref();
    let serial = title.map_or("unknown".into(), |title| format!("{:016X}", title.program_id()));
    let region = title.map_or("unknown", |title| region(&title.ncch.product_code));
    let mut out = String::new();
    let mut field = |key: &str, value: &str| out.push_str(&format!("{key}: {value}\n"));
    field("Name", name);
    field("Serial", &serial);
    field("Region", region);
    field("OS", &os());
    field("CPU", &cpu());
    field("GPU", &gpu);
    field("BlueOrb version", concat!("v", env!("CARGO_PKG_VERSION")));
    field("Recompiled", if system.recompiled.is_some() { "yes" } else { "no" });
    field("Status", "");
    field("What happens", "");
    out.push_str("\n```\n");
    for line in &recent[recent.len().saturating_sub(REPORT_LINES)..] {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("```\n");
    out
}

/// the region a product code's last letter stands for, `CTR-P-ARAP` for Europe
fn region(product_code: &str) -> &'static str {
    match product_code.trim_end_matches('\0').chars().last() {
        Some('E') => "USA",
        Some('P') => "EUR",
        Some('J') => "JPN",
        Some('K') => "KOR",
        Some('C') => "CHN",
        Some('T') => "TWN",
        Some('A') => "World",
        _ => "unknown",
    }
}

/// the system's name, the distro's on Linux
fn os() -> String {
    let pretty = std::fs::read_to_string("/etc/os-release").ok().and_then(|release| {
        release.lines().find_map(|line| line.strip_prefix("PRETTY_NAME=").map(|name| name.trim_matches('"').to_owned()))
    });
    match (std::env::consts::OS, pretty) {
        ("linux", Some(name)) => format!("Linux ({name})"),
        ("windows", _) => "Windows".into(),
        ("macos", _) => "macOS".into(),
        (os, _) => os.into(),
    }
}

/// the processor's name, as it gives it
fn cpu() -> String {
    #[cfg(target_arch = "x86_64")]
    {
        let mut bytes = Vec::with_capacity(48);
        for leaf in 0x8000_0002u32..=0x8000_0004 {
            let regs = std::arch::x86_64::__cpuid(leaf);
            for word in [regs.eax, regs.ebx, regs.ecx, regs.edx] {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
        }
        let name = String::from_utf8_lossy(&bytes).trim_matches(char::from(0)).trim().to_owned();
        if !name.is_empty() {
            return name;
        }
    }
    "unknown".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presenters_name_the_gpu() {
        assert_eq!(device("Vulkan on NVIDIA GeForce RTX 3060").as_deref(), Some("NVIDIA GeForce RTX 3060 (Vulkan)"));
        assert_eq!(device("Vulkan on AMD Radeon 780M, the renderer's device too").as_deref(), Some("AMD Radeon 780M (Vulkan)"));
        assert_eq!(
            device("OpenGL 4.6 (Core Profile) Mesa 25.2.3 on Mesa Intel(R) Xe Graphics (TGL GT2)").as_deref(),
            Some("Mesa Intel(R) Xe Graphics (TGL GT2) (OpenGL)")
        );
        assert_eq!(device("presenting at 60 Hz"), None);
    }

    #[test]
    fn product_codes_name_their_region() {
        assert_eq!(region("CTR-P-ARAP"), "EUR");
        assert_eq!(region("CTR-P-AJRE"), "USA");
        assert_eq!(region("CTR-P-ABCJ\0\0\0\0\0\0"), "JPN");
        assert_eq!(region(""), "unknown");
    }
}
