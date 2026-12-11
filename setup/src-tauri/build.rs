//! Bakes the Wisp NSIS installer into Wisp Setup.
//!
//! `WISP_NSIS_INSTALLER` names the installer to embed; by default it is the one
//! `tauri build` made for this version in `src-tauri/target/release/bundle/nsis`.
//! Without it (e.g. `cargo check` on a fresh clone) the setup still builds,
//! with an empty payload, and says so instead of installing.

use std::path::{Path, PathBuf};

/// The commands the setup window may call (each becomes `allow-<name>`).
const COMMANDS: &[&str] = &[
    "info",
    "ready",
    "window_action",
    "pick_folder",
    "check_dir",
    "install",
    "uninstall",
    "progress",
    "launch",
    "open_licence",
];

fn main() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = manifest.join("../../src-tauri");
    let version = env!("CARGO_PKG_VERSION");

    println!("cargo:rerun-if-env-changed=WISP_NSIS_INSTALLER");
    let installer = std::env::var_os("WISP_NSIS_INSTALLER")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            app.join(format!("target/release/bundle/nsis/Wisp_{version}_x64-setup.exe"))
        });
    println!("cargo:rerun-if-changed={}", installer.display());

    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let payload = out.join("payload.exe");
    let embedded = match std::fs::read(&installer) {
        Ok(bytes) => {
            std::fs::write(&payload, bytes).unwrap();
            true
        }
        Err(_) => {
            println!(
                "cargo:warning=no Wisp installer at {}: this setup cannot install",
                installer.display()
            );
            std::fs::write(&payload, []).unwrap();
            false
        }
    };
    println!("cargo:rustc-env=WISP_PAYLOAD={}", payload.display());
    println!("cargo:rustc-env=WISP_PAYLOAD_EMBEDDED={embedded}");

    // What the install folder holds when done (wisp.exe), for the progress bar.
    let exe = app.join("target/release/wisp.exe");
    println!("cargo:rerun-if-changed={}", exe.display());
    let size = std::fs::metadata(&exe).map(|m| m.len()).unwrap_or(16 << 20);
    println!("cargo:rustc-env=WISP_APP_SIZE={size}");

    let windows = tauri_build::WindowsAttributes::new()
        .window_icon_path("../../src-tauri/icons/icon.ico")
        .app_manifest(include_str!("setup.exe.manifest"));
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .windows_attributes(windows)
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}
