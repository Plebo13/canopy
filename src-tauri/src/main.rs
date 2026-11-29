// Prevents an additional console window on Windows in release builds. Do not remove.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Git started Canopy as its askpass program: answer and exit.
    if let Some(code) = canopy_lib::git::askpass::client_main() {
        std::process::exit(code);
    }
    canopy_lib::run();
}
