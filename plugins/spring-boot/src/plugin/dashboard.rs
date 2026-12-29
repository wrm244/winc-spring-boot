//! Event handling for the dashboard page.

use crate::host;
use crate::plugin::actions;
use crate::plugin::state::State;
use crate::plugin::{lock, render_page, update_node};
use crate::springboot::CommandKind;
use crate::ui;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use winc_plugin::Host;

pub fn handle(host: &Host, shared: &Arc<Mutex<State>>, method: &str, params: &Value) {
    let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
    match (method, id) {
        ("winc/click", "scan") => {
            lock(shared).scan();
            render_page(host, shared, "dashboard");
        }
        ("winc/click", "apps") => {
            if let Some(item) = params.get("item").and_then(Value::as_str) {
                lock(shared).selected_app = Some(item.to_owned());
                render_page(host, shared, "dashboard");
            }
        }
        ("winc/click", "run") => with_selected(host, shared, |app_id| {
            if let Err(message) = actions::start_app(host, shared, app_id, true) {
                host::error(host, &message);
            }
        }),
        ("winc/click", "stop") => with_selected(host, shared, |app_id| {
            if let Err(message) = actions::stop_app(host, shared, app_id) {
                host::error(host, &message);
            }
        }),
        ("winc/click", "restart") => with_selected(host, shared, |app_id| {
            if let Err(message) = actions::stop_app(host, shared, app_id) {
                host::error(host, &message);
            }
            if let Err(message) = actions::start_app(host, shared, app_id, true) {
                host::error(host, &message);
            }
        }),
        ("winc/click", "build") => with_selected(host, shared, |app_id| {
            if let Err(message) = actions::launch_build(host, shared, app_id, CommandKind::Build) {
                host::error(host, &message);
            }
        }),
        ("winc/click", "test") => with_selected(host, shared, |app_id| {
            if let Err(message) = actions::launch_build(host, shared, app_id, CommandKind::Test) {
                host::error(host, &message);
            }
        }),
        ("winc/click", "open") => {
            let url = {
                let state = lock(shared);
                state
                    .selected_app
                    .as_deref()
                    .and_then(|id| state.app_url_for(id))
            };
            match url {
                Some(url) => {
                    if let Err(message) = host::open_url(host, &url) {
                        host::error(
                            host,
                            &host
                                .messages()
                                .format("actions.error.url", &[("detail", &message)]),
                        );
                    }
                }
                None => host::error(host, host.tr("actions.no_url")),
            }
        }
        ("winc/click", "open-main") => {
            let main = {
                let state = lock(shared);
                state.selected_app().and_then(|app| app.main_class.clone())
            };
            if let Some(main) = main {
                host::open_file(host, &main.file, main.line);
            }
        }
        ("winc/change", "profiles") => {
            let app_id = lock(shared).selected_app.clone();
            let Some(app_id) = app_id else {
                return;
            };
            let names = {
                let mut state = lock(shared);
                let profiles = state
                    .app(&app_id)
                    .map(|app| app.profiles.clone())
                    .unwrap_or_default();
                let indices = params
                    .get("value")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_u64)
                            .filter_map(|index| profiles.get(index as usize).cloned())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                state.run_options_mut(&app_id).selected_profiles = indices.clone();
                indices
            };
            let _ = names;
            update_preview(host, shared, &app_id);
        }
        ("winc/input" | "winc/submit", "extra-profiles") => {
            let value = params
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let app_id = lock(shared).selected_app.clone();
            if let Some(app_id) = app_id {
                lock(shared).run_options_mut(&app_id).extra_profiles = value.to_owned();
                update_preview(host, shared, &app_id);
            }
        }
        ("winc/input" | "winc/submit", "args") => {
            let value = params
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let app_id = lock(shared).selected_app.clone();
            if let Some(app_id) = app_id {
                lock(shared).run_options_mut(&app_id).args = value.to_owned();
                update_preview(host, shared, &app_id);
            }
        }
        _ => {}
    }
}

fn with_selected(host: &Host, shared: &Arc<Mutex<State>>, action: impl FnOnce(&str)) {
    let Some(app_id) = lock(shared).selected_app.clone() else {
        host::error(host, host.tr("actions.no_apps"));
        return;
    };
    action(&app_id);
}

fn update_preview(host: &Host, shared: &Arc<Mutex<State>>, app_id: &str) {
    let node = {
        let state = lock(shared);
        ui::dashboard::preview_node(&state, app_id, host.messages())
    };
    update_node(host, shared, "dashboard", "cmd-preview", node);
}
