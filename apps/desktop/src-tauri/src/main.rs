// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // This Tauri shell does not embed the native helper server. Fail honestly
    // instead of launching a second GUI when spawned as `<app> --helper ...`.
    // Packaged deployments that expose a helper-capable app binary can point
    // GOLDENDIVE_HELPER_BIN at it; the lifecycle manager still spawns with the
    // safe argv [--helper, --socket, PATH] and a child-only auth token.
    if std::env::args().skip(1).any(|arg| arg == "--helper") {
        eprintln!(
            "goldendive-desktop: --helper is not embedded in this Tauri shell; use the Goldendive app binary (set GOLDENDIVE_HELPER_BIN) that implements `--helper --socket PATH`"
        );
        std::process::exit(2);
    }
    goldendive_desktop_lib::run();
}
