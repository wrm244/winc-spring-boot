//! Winc code plugin entry point: dispatch notifications and requests to page modules.

mod actions;
mod config_page;
mod dashboard;
mod docs;
mod initializr_page;
mod runtime_page;
pub mod state;
mod watcher;

use crate::host;
use crate::ui;
use serde_json::{Value, json};
use state::State;
use std::sync::{Arc, Mutex, MutexGuard};
use winc_plugin::{Call, Fault, Handler, Host, Reply};

const WATCH_PATTERNS: [&str; 16] = [
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "application*.properties",
    "application*.yml",
    "application*.yaml",
    "bootstrap*.properties",
    "bootstrap*.yml",
    "bootstrap*.yaml",
    "*Application.java",
    "*Application.kt",
    "spring-configuration-metadata.json",
    "additional-spring-configuration-metadata.json",
    "*.jar",
];

#[derive(Default)]
pub struct Plugin {
    state: Arc<Mutex<State>>,
}

pub fn lock<'a>(shared: &'a Arc<Mutex<State>>) -> MutexGuard<'a, State> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Render `page` to every open tab when it is showing.
pub fn render_page(host: &Host, shared: &Arc<Mutex<State>>, page: &str) {
    let nodes = {
        let state = lock(shared);
        if !state.page_open(page) {
            return;
        }
        let messages = host.messages();
        match page {
            "dashboard" => ui::dashboard::render(&state, messages),
            "runconfig" => ui::runconfig::render(&state, messages),
            "runtime" => ui::runtime::render(&state, messages),
            "initializr" => ui::initializr::render(&state, messages),
            _ => return,
        }
    };
    host.notify("winc/render", json!({ "page": page, "nodes": nodes }));
}

/// Replace one node of an open page without re-rendering the rest of it.
pub fn update_node(host: &Host, shared: &Arc<Mutex<State>>, page: &str, id: &str, node: Value) {
    if !lock(shared).page_open(page) {
        return;
    }
    host.notify(
        "winc/update",
        json!({ "page": page, "id": id, "node": node }),
    );
}

/// Send the dynamic dashboard node replacements after process state changes.
pub fn dashboard_updates(host: &Host, shared: &Arc<Mutex<State>>) {
    {
        let state = lock(shared);
        if state.page_open("dashboard") {
            let updates = ui::dashboard::updates(&state, host.messages());
            drop(state);
            for (id, node) in updates {
                host.notify(
                    "winc/update",
                    json!({ "page": "dashboard", "id": id, "node": node }),
                );
            }
        }
    }
    if lock(shared).page_open("runconfig") {
        config_page::render_all_tabs(host, shared);
    }
}

impl Plugin {
    fn initialize(&self, host: &Host, params: &Value) {
        {
            let mut state = lock(&self.state);
            state.set_settings(params.get("settings").unwrap_or(&Value::Null));
            let workspace = params
                .pointer("/workspace/path")
                .and_then(Value::as_str)
                .map(std::path::PathBuf::from);
            let folders = params
                .get("folders")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|place| place.get("path").and_then(Value::as_str))
                        .map(std::path::PathBuf::from)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            state.set_workspace(workspace, folders);
        }
        let _ = host::watch_files(host, &WATCH_PATTERNS);
    }

    fn settings_changed(&self, host: &Host, params: &Value) {
        let initializr_changed = {
            let mut state = lock(&self.state);
            state.set_settings(params.get("settings").unwrap_or(&Value::Null))
        };
        render_page(host, &self.state, "dashboard");
        config_page::render_all_tabs(host, &self.state);
        render_page(host, &self.state, "runtime");
        if initializr_changed {
            let should_fetch = {
                let state = lock(&self.state);
                state.page_open("initializr")
                    && state.initializr.metadata.is_none()
                    && !state.initializr.loading_metadata
            };
            if should_fetch {
                initializr_page::fetch(host, &self.state);
                return;
            }
        }
        render_page(host, &self.state, "initializr");
    }

    fn workspace_changed(&self, host: &Host, params: &Value) {
        {
            let mut state = lock(&self.state);
            let workspace = params
                .get("path")
                .and_then(Value::as_str)
                .map(std::path::PathBuf::from);
            let folders = state.folders.clone();
            state.set_workspace(workspace, folders);
        }
        render_page(host, &self.state, "dashboard");
        config_page::render_all_tabs(host, &self.state);
        render_page(host, &self.state, "runtime");
        render_page(host, &self.state, "initializr");
    }

    fn folders_changed(&self, host: &Host, params: &Value) {
        {
            let mut state = lock(&self.state);
            let folders = params
                .get("folders")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|place| place.get("path").and_then(Value::as_str))
                        .map(std::path::PathBuf::from)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            state.set_folders(folders);
        }
        render_page(host, &self.state, "dashboard");
        config_page::render_all_tabs(host, &self.state);
        render_page(host, &self.state, "runtime");
    }

    fn files_changed(&self, host: &Host) {
        {
            let mut state = lock(&self.state);
            state.scan();
        }
        render_page(host, &self.state, "dashboard");
        config_page::render_all_tabs(host, &self.state);
        render_page(host, &self.state, "runtime");
    }

    fn page_opened(&self, host: &Host, params: &Value) {
        let Some(page) = params.get("page").and_then(Value::as_str) else {
            return;
        };
        if page == "runconfig"
            && let Some(tab) = params.get("tab").and_then(Value::as_u64)
        {
            config_page::on_page_opened(
                host,
                &self.state,
                tab,
                params.get("path").and_then(Value::as_str),
            );
            return;
        }
        if let Some(tab) = params.get("tab").and_then(Value::as_u64) {
            lock(&self.state).record_page_opened(page, tab);
        }
        match page {
            "dashboard" | "runconfig" | "runtime" => render_page(host, &self.state, page),
            "initializr" => initializr_page::on_opened(host, &self.state),
            _ => {}
        }
    }

    fn page_closed(&self, params: &Value) {
        if let Some(tab) = params.get("tab").and_then(Value::as_u64) {
            lock(&self.state).record_page_closed(tab);
        }
    }

    fn page_event(&self, host: &Host, method: &str, params: &Value) {
        let page = params
            .get("page")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
        match page {
            "dashboard" if id.starts_with("cfg-") => {
                config_page::handle(host, &self.state, method, params);
            }
            "dashboard" => dashboard::handle(host, &self.state, method, params),
            "runconfig" => config_page::handle(host, &self.state, method, params),
            "runtime" => runtime_page::handle(host, &self.state, method, params),
            "initializr" => initializr_page::handle(host, &self.state, method, params),
            _ => {}
        }
    }

    fn action(&self, host: &Host, params: &Value) {
        let Some(action) = params.get("action").and_then(Value::as_str) else {
            return;
        };
        let context = params.get("context").cloned().unwrap_or(Value::Null);
        actions::handle(host, &self.state, action, &context);
    }
}

impl Handler for Plugin {
    fn notify(&self, host: &Host, method: &str, params: Value) {
        match method {
            "winc/initialize" => self.initialize(host, &params),
            "winc/settingsChanged" => self.settings_changed(host, &params),
            "winc/workspaceChanged" => self.workspace_changed(host, &params),
            "winc/foldersChanged" => self.folders_changed(host, &params),
            "winc/filesChanged" => self.files_changed(host),
            "winc/pageOpened" => self.page_opened(host, &params),
            "winc/pageClosed" => self.page_closed(&params),
            "winc/click" | "winc/change" | "winc/input" | "winc/submit" | "winc/activate" => {
                self.page_event(host, method, &params)
            }
            "winc/action" => self.action(host, &params),
            "winc/terminalExited" => {
                let changed = actions::on_terminal_exited(&self.state, &params);
                if changed {
                    dashboard_updates(host, &self.state);
                }
            }
            "winc/documentOpened" | "winc/documentChanged" | "winc/documentClosed" => {
                docs::notify(&self.state, method, &params)
            }
            _ => {}
        }
    }

    fn request(&self, host: &Host, call: &mut Call) -> Reply {
        match call.method.as_str() {
            "winc/completion" => docs::complete_request(host, &self.state, &call.params),
            _ => Err(Fault::Method.into()),
        }
    }
}
