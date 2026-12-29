//! The Services list: a compact list of Spring Boot configurations with inline
//! run/stop buttons. Configuration details live in the Run Configuration page.

use super::{button, heading, muted, panel, row, text, tr, tree, tree_item, trf};
use crate::plugin::state::{Phase, RunConfiguration, State};
use crate::springboot::App;
use serde_json::Value;
use winc_plugin::Messages;

pub fn render(state: &State, messages: &Messages) -> Vec<Value> {
    let mut nodes = Vec::new();
    let count = state.ordered_configs().len();
    nodes.push(row(
        Some("services-toolbar"),
        4,
        vec![
            muted(trf(
                messages,
                "services.count",
                &[("count", &count.to_string())],
            )),
            button(
                "add-config",
                &tr(messages, "services.add"),
                Some("winc:add"),
                false,
                state.apps.is_empty(),
            ),
            button(
                "scan",
                &tr(messages, "dashboard.scan"),
                Some("winc:refresh"),
                false,
                false,
            ),
        ],
    ));
    if state.apps.is_empty() {
        nodes.push(heading(tr(messages, "page.dashboard.title")));
        nodes.push(muted(tr(messages, "dashboard.empty")));
        nodes.push(muted(tr(messages, "dashboard.empty.hint")));
        return nodes;
    }
    nodes.push(panel(
        Some("services-list"),
        "surface",
        2,
        vec![services_tree(state, messages)],
    ));
    let Some(config) = state.selected_configuration() else {
        nodes.push(muted(tr(messages, "services.select_hint")));
        return nodes;
    };
    let Some(app) = state.app(&config.service_id) else {
        return nodes;
    };
    nodes.push(panel(
        Some("services-controls"),
        "card",
        6,
        vec![
            primary_actions_row(app, state, messages),
            tools_row(app, state, messages),
            status_line(state, app, messages),
            muted(tr(messages, "services.double_click_hint")),
        ],
    ));
    nodes
}

pub fn services_tree(state: &State, messages: &Messages) -> Value {
    let selected = state
        .selected_configuration()
        .map(|config| config.id.clone());
    let items: Vec<Value> = state
        .ordered_configs()
        .into_iter()
        .filter_map(|config| {
            let app = state.app(&config.service_id)?;
            Some(config_item(state, config, app, messages))
        })
        .collect();
    tree("services-tree", selected.as_deref(), items)
}

fn config_item(state: &State, config: &RunConfiguration, app: &App, messages: &Messages) -> Value {
    let display = config.display_name(&app.name);
    let mut detail_parts = Vec::new();
    detail_parts.push(app.build.label().to_owned());
    if config.is_default {
        detail_parts.push(tr(messages, "services.default"));
    } else {
        detail_parts.push(tr(messages, "services.custom_badge"));
    }
    detail_parts.push(phase_brief(state, app, messages));
    let detail = detail_parts.join(" · ");
    let mut tooltip = app.path.to_string_lossy().into_owned();
    if !app.boot_version.is_empty() {
        tooltip.push_str(&format!("\nSpring Boot {}", app.boot_version));
    }
    if let Some(main) = &app.main_class {
        tooltip.push_str(&format!("\n{}", main.class));
    }
    let mut item = tree_item(&config.id, display, &detail, &tooltip);
    item["icon"] = Value::String("icons/spring-boot.svg".to_owned());
    item
}

fn primary_actions_row(app: &App, state: &State, messages: &Messages) -> Value {
    let active = state.is_active(&app.id);
    row(
        Some("svc-actions"),
        4,
        vec![
            button(
                "svc-run",
                &tr(messages, "dashboard.button.run"),
                Some("winc:run"),
                true,
                active,
            ),
            button(
                "svc-stop",
                &tr(messages, "dashboard.button.stop"),
                Some("winc:stop"),
                false,
                !active,
            ),
            button(
                "svc-restart",
                &tr(messages, "dashboard.button.restart"),
                Some("winc:restart"),
                false,
                !active,
            ),
            button(
                "svc-edit",
                &tr(messages, "services.edit"),
                Some("winc:configure"),
                false,
                false,
            ),
        ],
    )
}

fn tools_row(app: &App, state: &State, messages: &Messages) -> Value {
    let active = state.is_active(&app.id);
    row(
        Some("svc-tools"),
        4,
        vec![
            button(
                "svc-build",
                &tr(messages, "dashboard.button.build"),
                Some("winc:build"),
                false,
                false,
            ),
            button(
                "svc-test",
                &tr(messages, "dashboard.button.test"),
                Some("winc:test"),
                false,
                false,
            ),
            button(
                "svc-terminal",
                &tr(messages, "services.show_terminal"),
                Some("winc:terminal"),
                false,
                !active,
            ),
            button(
                "svc-open",
                &tr(messages, "dashboard.button.open"),
                Some("winc:open"),
                false,
                state.app_url_for(&app.id).is_none(),
            ),
            button(
                "svc-open-main",
                &tr(messages, "dashboard.button.open_main"),
                Some("winc:code"),
                false,
                app.main_class.is_none(),
            ),
        ],
    )
}

fn status_line(state: &State, app: &App, messages: &Messages) -> Value {
    let mut node = text(status_text(state, app, messages));
    node["id"] = Value::String("svc-status".to_owned());
    node
}

fn phase_brief(state: &State, app: &App, messages: &Messages) -> String {
    let Some(process) = state.processes.get(&app.id) else {
        return tr(messages, "dashboard.brief.stopped");
    };
    match process.phase {
        Phase::Starting => tr(messages, "dashboard.brief.starting"),
        Phase::Running => match process
            .port
            .or_else(|| state.effective_config(&app.id).app_port)
        {
            Some(port) => trf(
                messages,
                "dashboard.brief.running",
                &[("port", &port.to_string())],
            ),
            None => tr(messages, "dashboard.brief.running_plain"),
        },
        Phase::Failed => tr(messages, "dashboard.brief.failed"),
        Phase::Exited => tr(messages, "dashboard.brief.exited"),
        Phase::Stopped => tr(messages, "dashboard.brief.stopped"),
    }
}

pub(crate) fn status_text(state: &State, app: &App, messages: &Messages) -> String {
    let Some(process) = state.processes.get(&app.id) else {
        return match state.app_url_for(&app.id) {
            Some(url) => trf(messages, "dashboard.status.stopped_url", &[("url", &url)]),
            None => tr(messages, "dashboard.status.stopped"),
        };
    };
    match process.phase {
        Phase::Starting => tr(messages, "dashboard.status.starting"),
        Phase::Running => {
            let url = process
                .app_url
                .clone()
                .or_else(|| state.app_url_for(&app.id));
            match url {
                Some(url) => trf(messages, "dashboard.status.running", &[("url", &url)]),
                None => tr(messages, "dashboard.status.running_plain"),
            }
        }
        Phase::Failed => {
            if let Some(reason) = process.failure.as_deref() {
                trf(messages, "dashboard.status.failed", &[("reason", reason)])
            } else if process.exit.is_some() {
                exit_text(process, messages)
            } else {
                tr(messages, "dashboard.status.failed_unknown")
            }
        }
        Phase::Exited => exit_text(process, messages),
        Phase::Stopped => match state.app_url_for(&app.id) {
            Some(url) => trf(messages, "dashboard.status.stopped_url", &[("url", &url)]),
            None => tr(messages, "dashboard.status.stopped"),
        },
    }
}

fn exit_text(process: &crate::plugin::state::ProcessState, messages: &Messages) -> String {
    let Some(exit) = &process.exit else {
        return tr(messages, "dashboard.status.exited_unknown");
    };
    if let Some(code) = exit.code {
        return trf(
            messages,
            "dashboard.status.exited",
            &[("code", &code.to_string())],
        );
    }
    if let Some(signal) = &exit.signal {
        return trf(messages, "dashboard.status.signal", &[("signal", signal)]);
    }
    tr(messages, "dashboard.status.exited_unknown")
}

/// Node replacements for live process changes, without rebuilding the whole page.
pub fn updates(state: &State, messages: &Messages) -> Vec<(&'static str, Value)> {
    let mut updates = Vec::new();
    if state.apps.is_empty() {
        return updates;
    }
    updates.push(("services-tree", services_tree(state, messages)));
    if let Some(config) = state.selected_configuration()
        && let Some(app) = state.app(&config.service_id)
    {
        updates.push(("svc-actions", primary_actions_row(app, state, messages)));
        updates.push(("svc-tools", tools_row(app, state, messages)));
        updates.push(("svc-status", status_line(state, app, messages)));
    }
    updates
}
