//! The NexOS Browser program (Linux and macOS; on Windows, CEF's sandboxed
//! bootstrap starts the library instead).

fn main() -> std::process::ExitCode {
    let code = nexos_browser::run(std::ptr::null_mut());
    std::process::ExitCode::from(code.clamp(0, 255) as u8)
}
