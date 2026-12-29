//! Event handling for the Services page.

use crate::host;
use crate::plugin::actions;
use crate::plugin::state::{RunConfiguration, State};
use crate::plugin::{lock, render_page};
use crate::springboot::CommandKind;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use winc_plugin::Host;

pub fn handle(host: &Host, shared: &Arc<Mutex<State>>, method: &str, params: &Value) {
    let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
    match (method, id) {
        ("winc/click", "scan") => {
            lock(shared).scan();
            render_page(host, shared, "dashboard");
            render_page(host, shared, "runconfig");
        }
        ("winc/click", "services-tree") => {
            if let Some(item) = params.get("item").and_then(Value::as_str) {
                let double = {
                    let mut state = lock(shared);
                    if !state.select_config(item) {
                        return;
                    }
                    let now = std::time::Instant::now();
                    let is_double = state.last_tree_click.as_ref().is_some_and(|(last, when)| {
                        last == item
                            && now.duration_since(*when) < std::time::Duration::from_millis(450)
                    });
                    state.last_tree_click = if is_double {
                        None
                    } else {
                        Some((item.to_owned(), now))
                    };
                    is_double
                };
                if double {
                    if let Err(message) = actions::start_config(host, shared, item, true) {
                        host::error(host, &message);
                    }
                    render_page(host, shared, "dashboard");
                    return;
                }
                render_page(host, shared, "dashboard");
            }
        }
        ("winc/click", "add-config") => {
            crate::plugin::config_page::add_custom_for_selected(host, shared);
        }
        ("winc/click", "svc-edit") => {
            if let Some(config_id) = selected_config_id(shared) {
                open_config_page(host, shared, &config_id);
            }
        }
        ("winc/click", "svc-run") => {
            if let Some(config_id) = selected_config_id(shared)
                && let Err(message) = actions::start_config(host, shared, &config_id, true)
            {
                host::error(host, &message);
            }
        }
        ("winc/click", "svc-stop") => with_selected(host, shared, |app_id| {
            if let Err(message) = actions::stop_app(host, shared, app_id) {
                host::error(host, &message);
            }
        }),
        ("winc/click", "svc-restart") => with_selected(host, shared, |app_id| {
            if let Err(message) = actions::stop_app(host, shared, app_id) {
                host::error(host, &message);
            }
            if let Err(message) = actions::start_app(host, shared, app_id, true) {
                host::error(host, &message);
            }
        }),
        ("winc/click", "svc-build") => with_selected(host, shared, |app_id| {
            if let Err(message) = actions::launch_build(host, shared, app_id, CommandKind::Build) {
                host::error(host, &message);
            }
        }),
        ("winc/click", "svc-test") => with_selected(host, shared, |app_id| {
            if let Err(message) = actions::launch_build(host, shared, app_id, CommandKind::Test) {
                host::error(host, &message);
            }
        }),
        ("winc/click", "svc-open") => {
            let url = {
                let state = lock(shared);
                state
                    .selected_app()
                    .and_then(|app| state.app_url_for(&app.id))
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
        ("winc/click", "svc-open-main") => {
            let main = {
                let state = lock(shared);
                state.selected_app().and_then(|app| app.main_class.clone())
            };
            if let Some(main) = main {
                host::open_file(host, &main.file, main.line);
            }
        }
        ("winc/click", "svc-terminal") => show_terminal(host, shared),
        _ => {}
    }
}

fn selected_config(shared: &Arc<Mutex<State>>) -> Option<RunConfiguration> {
    lock(shared).selected_configuration().cloned()
}

fn selected_config_id(shared: &Arc<Mutex<State>>) -> Option<String> {
    selected_config(shared).map(|config| config.id)
}

fn with_selected(host: &Host, shared: &Arc<Mutex<State>>, action: impl FnOnce(&str)) {
    let Some(app_id) = selected_config(shared).map(|config| config.service_id) else {
        host::error(host, host.tr("actions.no_apps"));
        return;
    };
    action(&app_id);
}

fn open_config_page(host: &Host, shared: &Arc<Mutex<State>>, config_id: &str) {
    crate::plugin::config_page::open_config_tab(host, shared, config_id);
}

fn show_terminal(host: &Host, shared: &Arc<Mutex<State>>) {
    let terminal_id = {
        let state = lock(shared);
        state
            .selected_configuration()
            .and_then(|config| state.processes.get(&config.service_id))
            .filter(|process| process.active())
            .map(|process| process.terminal_id)
    };
    let Some(terminal_id) = terminal_id else {
        host::error(host, host.tr("actions.no_running"));
        return;
    };
    if let Err(detail) = host::show_terminal(host, terminal_id) {
        host::error(
            host,
            &host
                .messages()
                .format("actions.error.terminal", &[("detail", &detail)]),
        );
    }
}
