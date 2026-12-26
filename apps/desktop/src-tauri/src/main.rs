// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // This Tauri shell does not implement the native helper server itself.
    // Packaged builds bundle a sibling `goldendive-helper` sidecar which the
    // lifecycle manager spawns (or `GOLDENDIVE_HELPER_BIN` can override it).
    // Fail honestly instead of launching a second GUI if invoked as `--helper`.
    if std::env::args().skip(1).any(|arg| arg == "--helper") {
        eprintln!(
            "goldendive-desktop: --helper is not embedded in this Tauri shell; the lifecycle manager spawns the bundled goldendive-helper sidecar (or set GOLDENDIVE_HELPER_BIN to a helper-capable binary implementing `--helper --socket PATH`)"
        );
        std::process::exit(2);
    }
    goldendive_desktop_lib::run();
}
