//! Looks for a newer Wisp on GitHub Releases (the endpoint and public key are
//! in tauri.conf.json). Checks a little after startup and every 6 hours while
//! the auto-check setting is on; the flyout and Settings show what it found and
//! install it themselves through the updater plugin.

use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

use crate::AppState;

const FIRST_CHECK: Duration = Duration::from_secs(30);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

/// The newer version found by the last check, if any.
#[derive(Default)]
pub struct Available(Mutex<Option<UpdateInfo>>);

pub fn setup(app: &AppHandle) {
    app.manage(Available::default());
    let app = app.clone();
    std::thread::Builder::new()
        .name("wisp-updates".into())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK);
            loop {
                let on = app
                    .state::<AppState>()
                    .settings
                    .lock()
                    .map(|s| s.auto_update)
                    .unwrap_or(true);
                if on {
                    if let Err(e) = tauri::async_runtime::block_on(check(&app)) {
                        log::warn!("update check: {e}");
                    }
                }
                std::thread::sleep(EVERY);
            }
        })
        .ok();
}

async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    let info = update.map(|u| UpdateInfo {
        version: u.version,
        notes: u.body,
    });
    if let Ok(mut slot) = app.state::<Available>().0.lock() {
        *slot = info.clone();
    }
    let _ = app.emit("update://status", &info);
    Ok(info)
}

#[tauri::command]
pub fn update_status(available: State<'_, Available>) -> Option<UpdateInfo> {
    available.0.lock().ok().and_then(|a| a.clone())
}

/// Settings' "Check for updates" button.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    check(&app).await
}
