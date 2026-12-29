//! Event handling and refresh jobs for the Runtime page.

use crate::host;
use crate::plugin::state::State;
use crate::plugin::{lock, render_page};
use crate::runtime::{RuntimeError, fetch_snapshot};
use crate::ui;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use winc_plugin::Host;

pub fn handle(host: &Host, shared: &Arc<Mutex<State>>, method: &str, params: &Value) {
    let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
    match (method, id) {
        ("winc/change", "rt-app") => {
            let Some(index) = params.get("value").and_then(Value::as_u64) else {
                return;
            };
            let app_id = {
                let state = lock(shared);
                state.apps.get(index as usize).map(|app| app.id.clone())
            };
            if let Some(app_id) = app_id {
                lock(shared).select_app(&app_id);
                render_page(host, shared, "dashboard");
                render_page(host, shared, "runconfig");
                render_page(host, shared, "runtime");
            }
        }
        ("winc/click", "rt-refresh") => refresh(host, shared, None),
        ("winc/click", "rt-open") => {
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
        ("winc/change", "rt-tabs") => {
            let Some(value) = params.get("value").and_then(Value::as_u64) else {
                return;
            };
            let app_id = lock(shared).selected_app.clone();
            if let Some(app_id) = app_id {
                lock(shared).runtime_mut(&app_id).tab = value as usize;
            }
            render_page(host, shared, "runtime");
        }
        ("winc/input" | "winc/submit", "rt-url") => {
            let value = params
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let app_id = lock(shared).selected_app.clone();
            if let Some(app_id) = app_id {
                lock(shared).runtime_mut(&app_id).url_override = value.to_owned();
            }
            if method == "winc/submit" {
                render_page(host, shared, "runtime");
            }
        }
        ("winc/input" | "winc/submit", "rt-filter") => {
            let value = params
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let app_id = lock(shared).selected_app.clone();
            let Some(app_id) = app_id else {
                return;
            };
            lock(shared).runtime_mut(&app_id).filter = value.to_owned();
            if method == "winc/submit" {
                render_page(host, shared, "runtime");
                return;
            }
            let updates = {
                let state = lock(shared);
                if !state.page_open("runtime") {
                    return;
                }
                ui::runtime::filter_updates(&state, host.messages())
            };
            for (node_id, node) in updates {
                host.notify(
                    "winc/update",
                    json!({"page": "runtime", "id": node_id, "node": node}),
                );
            }
        }
        _ => {}
    }
}

/// Fetch Actuator data for the selected app (or `app_id`) in a background thread.
pub fn refresh(host: &Host, shared: &Arc<Mutex<State>>, app_id: Option<String>) {
    let app_id = app_id.or_else(|| lock(shared).selected_app.clone());
    let Some(app_id) = app_id else {
        host::error(host, host.tr("runtime.no_apps"));
        return;
    };
    let url = {
        let state = lock(shared);
        if state.app(&app_id).is_none() {
            return;
        }
        let view = state.runtime_view(&app_id);
        ui::runtime::effective_url(&state, &app_id, &view)
    };
    let Some(url) = url else {
        let mut state = lock(shared);
        let view = state.runtime_mut(&app_id);
        view.fetching = false;
        view.error = Some(RuntimeError {
            key: "runtime.error.no_url",
            detail: String::new(),
        });
        drop(state);
        render_page(host, shared, "runtime");
        return;
    };
    let generation = {
        let mut state = lock(shared);
        let view = state.runtime_mut(&app_id);
        if view.fetching {
            return;
        }
        view.fetching = true;
        view.error = None;
        view.generation += 1;
        view.generation
    };
    render_page(host, shared, "runtime");
    let token = host::get_secret(host, "actuatorToken");
    let thread_host = host.clone();
    let thread_shared = shared.clone();
    let thread_app = app_id.clone();
    let spawned = std::thread::Builder::new()
        .name("spring-boot-actuator".to_owned())
        .spawn(move || {
            let result = fetch_snapshot(&url, token.as_deref());
            let current = {
                let mut state = lock(&thread_shared);
                let view = state.runtime_mut(&thread_app);
                if view.generation != generation {
                    false
                } else {
                    view.fetching = false;
                    match result {
                        Ok(snapshot) => {
                            view.snapshot = Some(snapshot);
                            view.error = None;
                        }
                        Err(error) => {
                            view.error = Some(error);
                        }
                    }
                    true
                }
            };
            if current {
                render_page(&thread_host, &thread_shared, "runtime");
            }
        });
    if spawned.is_err() {
        let mut state = lock(shared);
        let view = state.runtime_mut(&app_id);
        if view.generation == generation {
            view.fetching = false;
            view.error = Some(RuntimeError {
                key: "runtime.error.thread",
                detail: String::new(),
            });
        }
        drop(state);
        render_page(host, shared, "runtime");
    }
}
