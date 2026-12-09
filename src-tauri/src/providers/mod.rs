//! Result providers. Each provider turns a query into scored candidates.
//!
//! To add a provider: implement [`Provider`], then register it in
//! [`crate::search::Engine::new`].

pub mod apps;
pub mod brightness;
pub mod calc;
pub mod color;
pub mod files;
pub mod settings;
pub mod system;
pub mod web;

use serde::{Deserialize, Serialize};

/// What happens when the user runs a result. Sent to the frontend and back
/// again unchanged, so it must stay serialisable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    /// Open a file, shortcut or shell target (`shell:AppsFolder\<AUMID>`).
    Launch { target: String },
    /// Copy text to the clipboard.
    Copy { text: String },
    /// Run a built-in system command.
    System { command: system::SystemCommand },
    /// Open a URL in the default browser.
    OpenUrl { url: String },
    /// Show a file in Explorer.
    Reveal { path: String },
    /// Run a program elevated (Windows asks first).
    RunAsAdmin { path: String },
    /// Turn on whole-drive file indexing.
    IndexDrives,
    /// Open the screen colour picker.
    PickColor,
    /// Show a colour in the colour view (handled by the UI).
    ShowColor { hex: String },
    /// Open the tray flyout, where the brightness sliders are.
    ShowBrightness,
    /// Open Wisp's Settings window.
    ShowSettings,
}

/// A further thing to do with a result, besides Enter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemAction {
    pub label: String,
    pub action: Action,
}

impl ItemAction {
    pub fn new(label: &str, action: Action) -> Self {
        Self {
            label: label.into(),
            action,
        }
    }
}

/// What the user restricted the search to (the filter chips).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    #[default]
    All,
    Apps,
    Files,
    Commands,
}

/// Broad category, used by the UI to pick a fallback glyph and label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    App,
    Calc,
    System,
    Web,
    File,
    Folder,
    /// A colour named in the query.
    Color,
    /// The screen colour picker command.
    Picker,
}

/// A single scored result produced by a provider.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    /// Stable id, used as the key for launch-frequency tracking.
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: Kind,
    pub action: Action,
    /// Secondary actions, in menu order.
    pub actions: Vec<ItemAction>,
    /// Path of a cached PNG icon, if any. Resolved to a data URL before it is
    /// sent to the UI.
    #[serde(skip)]
    pub icon_path: Option<std::path::PathBuf>,
    /// If set, the UI must ask the user to confirm with this prompt first.
    pub confirm: Option<String>,
    /// Provider relevance score (higher is better). Frequency boost is added
    /// on top by the search engine.
    pub score: i64,
}

/// Shared, read-only context handed to providers for one query.
pub struct QueryCtx<'a> {
    pub fuzzy: &'a crate::fuzzy::Fuzzy,
    /// Ids the user launches most, most frequent first.
    pub frequent: &'a [String],
}

pub trait Provider: Send + Sync {
    /// Short identifier, for logs.
    fn name(&self) -> &'static str;
    /// The scope this provider belongs to. `All` means it only takes part in
    /// unscoped searches (calculator, web).
    fn scope(&self) -> Scope {
        Scope::All
    }
    /// Return candidates for a (trimmed, non-empty) query.
    fn query(&self, query: &str, ctx: &QueryCtx) -> Vec<Candidate>;
    /// Candidates to offer for an empty query (e.g. frequently used apps).
    /// Called with the ids the user launches most, most frequent first.
    fn suggestions(&self, _frequent_ids: &[String]) -> Vec<Candidate> {
        Vec::new()
    }
    /// Everything worth listing when its scope is chosen with no query.
    fn browse(&self, frequent_ids: &[String]) -> Vec<Candidate> {
        self.suggestions(frequent_ids)
    }
}
