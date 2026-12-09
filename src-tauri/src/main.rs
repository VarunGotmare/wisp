// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The elevated file indexer is this same program with a flag: nothing
    // else to install, and none of the UI runs as admin.
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--indexer") {
        std::process::exit(wisp_lib::run_indexer(&args.next().unwrap_or_default()));
    }
    wisp_lib::run()
}
