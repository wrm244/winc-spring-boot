//! The Spring Boot dashboard page: application list, process controls and run options.

use super::{
    button, clip, code, column, heading, input, muted, row, select_multi, separator, subtle_button,
    text, tr, tree, tree_item, trf,
};
use crate::plugin::state::{Phase, ProcessState, State};
use crate::springboot::{App, Platform, preview_command};
use serde_json::Value;
use winc_plugin::Messages;

const PREVIEW_LIMIT: usize = 600;
const LOG_TAIL_CHARS: usize = 3000;

pub fn render(state: &State, messages: &Messages) -> Vec<Value> {
    let mut nodes = Vec::new();
    if state.apps.is_empty() {
        nodes.push(heading(tr(messages, "page.dashboard.title")));
        nodes.push(muted(tr(messages, "dashboard.empty")));
        nodes.push(muted(tr(messages, "dashboard.empty.hint")));
        nodes.push(row(
            None,
            4,
            vec![button(
                "scan",
                &tr(messages, "dashboard.scan"),
                Some("winc:refresh"),
                false,
                false,
            )],
        ));
        return nodes;
    }
    nodes.push(row(
        None,
        4,
        vec![
            muted(trf(
                messages,
                "dashboard.count",
                &[("count", &state.apps.len().to_string())],
            )),
            subtle_button(
                "scan",
                &tr(messages, "dashboard.scan"),
                Some("winc:refresh"),
                false,
            ),
        ],
    ));
    nodes.push(apps_tree(state, messages));
    nodes.push(separator());
    if let Some(app) = state.selected_app() {
        nodes.push(app_card(state, app, messages));
        nodes.push(separator());
        nodes.push(muted(tr(messages, "dashboard.output")));
        nodes.push(log_node(state, app));
        nodes.push(separator());
        nodes.push(muted(tr(messages, "dashboard.runtime_hint")));
    } else {
        nodes.push(muted(tr(messages, "dashboard.select_hint")));
    }
    nodes
}

fn apps_tree(state: &State, messages: &Messages) -> Value {
    let items = state
        .apps
        .iter()
        .map(|app| {
            let brief = phase_brief(state, app, messages);
            let detail = format!("{} · {brief}", app.build.label());
            let mut tooltip = app.path.to_string_lossy().into_owned();
            if !app.boot_version.is_empty() {
                tooltip.push_str(&format!("\nSpring Boot {}", app.boot_version));
            }
            if let Some(main) = &app.main_class {
                tooltip.push_str(&format!("\n{}", main.class));
            }
            tree_item(&app.id, &app.name, &detail, &tooltip)
        })
        .collect();
    tree("apps", state.selected_app.as_deref(), items)
}

fn app_card(state: &State, app: &App, messages: &Messages) -> Value {
    let active = state.is_active(&app.id);
    let mut meta = format!("{} · {}", app.build.label(), app.path.to_string_lossy());
    if !app.boot_version.is_empty() {
        meta.push_str(&format!(" · Spring Boot {}", app.boot_version));
    }
    let mut children = vec![
        heading(clip(&app.name, 120)),
        muted(meta),
        status_line(state, app, messages),
        actions_row1(active, messages),
        actions_row2(state, app, messages),
    ];
    children.push(run_options(state, app, messages));
    column(Some("app-card"), 6, children)
}

fn status_line(state: &State, app: &App, messages: &Messages) -> Value {
    let mut node = text(status_text(state, app, messages));
    node["id"] = Value::String("status-line".to_owned());
    node
}

fn actions_row1(active: bool, messages: &Messages) -> Value {
    row(
        Some("actions-row1"),
        4,
        vec![
            button(
                "run",
                &tr(messages, "dashboard.button.run"),
                Some("winc:run"),
                true,
                active,
            ),
            button(
                "stop",
                &tr(messages, "dashboard.button.stop"),
                Some("winc:stop"),
                false,
                !active,
            ),
            button(
                "restart",
                &tr(messages, "dashboard.button.restart"),
                Some("winc:restart"),
                false,
                !active,
            ),
        ],
    )
}

fn actions_row2(state: &State, app: &App, messages: &Messages) -> Value {
    let mut buttons = vec![
        button(
            "build",
            &tr(messages, "dashboard.button.build"),
            Some("winc:build"),
            false,
            false,
        ),
        button(
            "test",
            &tr(messages, "dashboard.button.test"),
            Some("winc:test"),
            false,
            false,
        ),
        button(
            "open",
            &tr(messages, "dashboard.button.open"),
            Some("winc:open"),
            false,
            state.app_url_for(&app.id).is_none(),
        ),
    ];
    if app.main_class.is_some() {
        buttons.push(button(
            "open-main",
            &tr(messages, "dashboard.button.open_main"),
            Some("winc:code"),
            false,
            false,
        ));
    }
    row(Some("actions-row2"), 4, buttons)
}

fn run_options(state: &State, app: &App, messages: &Messages) -> Value {
    let options = state.run_options(&app.id);
    let mut children = vec![muted(tr(messages, "dashboard.run_options"))];
    if !app.profiles.is_empty() {
        let names: Vec<String> = app.profiles.iter().take(100).cloned().collect();
        let selected: Vec<usize> = names
            .iter()
            .enumerate()
            .filter(|(_, name)| options.selected_profiles.contains(name))
            .map(|(index, _)| index)
            .collect();
        children.push(select_multi(
            "profiles",
            &tr(messages, "dashboard.profiles"),
            &names,
            &selected,
        ));
    }
    children.push(input(
        "extra-profiles",
        &tr(messages, "dashboard.extra_profiles"),
        &options.extra_profiles,
        &tr(messages, "dashboard.extra_profiles.placeholder"),
    ));
    children.push(input(
        "args",
        &tr(messages, "dashboard.args"),
        &options.args,
        "--server.port=8081 --debug=true",
    ));
    children.push(preview_node(state, &app.id, messages));
    column(Some("run-options"), 4, children)
}

fn log_node(state: &State, app: &App) -> Value {
    let body = state
        .processes
        .get(&app.id)
        .map(|process| process.log_tail.clone())
        .filter(|tail| !tail.trim().is_empty())
        .unwrap_or_default();
    code(Some("log-tail"), &body, "", LOG_TAIL_CHARS)
}

/// The command preview under the run options; also sent by `winc/update` while typing.
pub fn preview_node(state: &State, app_id: &str, messages: &Messages) -> Value {
    let Some(app) = state.app(app_id) else {
        return code(Some("cmd-preview"), "", "", PREVIEW_LIMIT);
    };
    let options = state.run_options(app_id);
    let result = preview_command(
        app,
        &state.settings,
        &options.selected_profiles,
        &options.extra_profiles,
        &options.args,
        Platform::current(),
    );
    match result {
        Ok(display) => code(Some("cmd-preview"), &display, "sh", PREVIEW_LIMIT),
        Err(error) => code(
            Some("cmd-preview"),
            &error.message(messages),
            "",
            PREVIEW_LIMIT,
        ),
    }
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

fn status_text(state: &State, app: &App, messages: &Messages) -> String {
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

fn exit_text(process: &ProcessState, messages: &Messages) -> String {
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
    updates.push(("apps", apps_tree(state, messages)));
    let Some(app) = state.selected_app() else {
        return updates;
    };
    let active = state.is_active(&app.id);
    updates.push(("status-line", status_line(state, app, messages)));
    updates.push(("actions-row1", actions_row1(active, messages)));
    updates.push(("actions-row2", actions_row2(state, app, messages)));
    updates.push(("log-tail", log_node(state, app)));
    updates
}
