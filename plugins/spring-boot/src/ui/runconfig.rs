//! Run Configuration page modeled on IntelliJ IDEA's "运行/调试配置":
//! a fixed-width selectable configuration list on the left and IDEA's fields on
//! the right, laid directly on the page background (Winc strips multiline input
//! borders inside cards and draws no stroke on unfocused inputs over card fills).

use super::dashboard;
use super::{button, checkbox, code, column, input, muted, row, select_dropdown, separator, tr};
use crate::plugin::state::{Phase, RunConfiguration, RunOptions, State};
use crate::springboot::{App, Platform, Settings, preview_command_with_vm};
use serde_json::{Value, json};
use winc_plugin::Messages;

const PREVIEW_LIMIT: usize = 2000;

pub const ON_UPDATE_VALUES: [&str; 3] = ["menu", "restart", "none"];
pub const ON_DEFOCUS_VALUES: [&str; 2] = ["none", "restart"];

pub fn jre_options(messages: &Messages) -> Vec<String> {
    let mut options = vec![tr(messages, "config.jre_default")];
    if let Ok(home) = std::env::var("JAVA_HOME")
        && !home.trim().is_empty()
    {
        options.push(home);
    }
    options
}

pub fn render(state: &State, messages: &Messages) -> Vec<Value> {
    match state.selected_configuration() {
        Some(config) => render_for_config(state, &config.id, messages),
        None => vec![muted(tr(messages, "config.error.missing"))],
    }
}

pub fn render_for_config(state: &State, config_id: &str, messages: &Messages) -> Vec<Value> {
    let Some(saved) = state.config(config_id) else {
        return vec![muted(tr(messages, "config.error.missing"))];
    };
    let draft = state
        .drafts
        .get(config_id)
        .cloned()
        .unwrap_or_else(|| saved.clone());
    let Some(app) = state
        .app(&draft.service_id)
        .or_else(|| state.app(&saved.service_id))
    else {
        return vec![muted(tr(messages, "config.error.missing"))];
    };
    vec![split_view(state, config_id, &draft, app, messages)]
}

fn field_label(label: &str) -> Value {
    json!({ "type": "text", "text": label })
}

fn group_title(title: impl Into<String>) -> Value {
    json!({
        "type": "text",
        "spans": [{ "text": title.into(), "bold": true }],
    })
}

/// Input without an inline caption so the box spans the full form width, with a label above it.
fn field_text(id: &str, label: &str, value: &str, placeholder: &str) -> Value {
    column(
        None,
        4,
        vec![field_label(label), input(id, "", value, placeholder)],
    )
}

fn field_area(id: &str, label: &str, value: &str, placeholder: &str, lines: u32) -> Value {
    let mut area = input(id, "", value, placeholder);
    area["multiline"] = Value::Bool(true);
    area["minLines"] = Value::from(lines);
    column(None, 4, vec![field_label(label), area])
}

/// Compact dropdown renders as a filled button box with chevron (non-compact draws plain text only).
fn compact_select(id: &str, options: &[String], selected: usize) -> Value {
    let mut node = select_dropdown(id, "", options, Some(selected));
    node["compact"] = Value::Bool(true);
    node
}

fn field_dropdown(id: &str, label: &str, options: &[String], selected: usize) -> Value {
    column(
        None,
        4,
        vec![field_label(label), compact_select(id, options, selected)],
    )
}

fn two_columns(left: Value, right: Value) -> Value {
    row(None, 16, vec![left, right])
}

fn empty_slot() -> Value {
    json!({"type": "box", "children": []})
}

fn side_list(state: &State, config_id: &str) -> Value {
    let ordered = state.ordered_configs();
    let labels: Vec<String> = ordered
        .iter()
        .map(|item| {
            let name = state
                .app(&item.service_id)
                .map(|app| app.name.as_str())
                .unwrap_or(&item.name);
            item.display_name(name).to_owned()
        })
        .collect();
    let selected_index = ordered
        .iter()
        .position(|item| item.id == config_id)
        .unwrap_or(0);
    // `kind: "list"` is a fixed-width Control inside a row, giving a narrow sidebar on the left.
    json!({
        "type": "select",
        "id": "cfg-side-list",
        "kind": "list",
        "label": "",
        "options": labels,
        "value": selected_index,
    })
}

fn split_view(
    state: &State,
    config_id: &str,
    config: &RunConfiguration,
    app: &App,
    messages: &Messages,
) -> Value {
    let active = state.is_active(&app.id);
    let fallback_main = tr(messages, "config.no_main_class");
    let left_list = side_list(state, config_id);

    // Right column: header toolbar + IDEA's Spring Boot fields + options + preview + footer.
    let toolbar = row(
        Some("cfg-toolbar"),
        6,
        vec![
            button(
                "cfg-add",
                &tr(messages, "config.new_button"),
                Some("winc:add"),
                false,
                state.apps.is_empty(),
            ),
            button(
                "cfg-delete",
                &tr(messages, "config.delete"),
                Some("winc:delete"),
                false,
                config.is_default,
            ),
            button(
                "cfg-reset",
                &tr(messages, "config.reset"),
                Some("winc:refresh"),
                false,
                false,
            ),
            button(
                "cfg-run",
                &tr(messages, "config.run"),
                Some("winc:run"),
                true,
                active,
            ),
            button(
                "cfg-stop",
                &tr(messages, "config.stop"),
                Some("winc:stop"),
                false,
                !active,
            ),
        ],
    );

    let mut fields = vec![
        toolbar,
        group_title(tr(messages, "config.section_boot")),
        separator(),
        two_columns(
            field_text(
                "cfg-name",
                &tr(messages, "config.name"),
                &config.name,
                &tr(messages, "config.name_placeholder"),
            ),
            field_dropdown(
                "cfg-target",
                &tr(messages, "config.run_at"),
                &[tr(messages, "config.run_at_default")],
                0,
            ),
        ),
        checkbox(
            "cfg-share",
            &tr(messages, "config.store_in_project"),
            config.options.store_in_project,
        ),
        field_label(&tr(messages, "config.main_class")),
        code(
            Some("cfg-main-class"),
            app.main_class
                .as_ref()
                .map(|m| m.class.as_str())
                .unwrap_or(&fallback_main),
            "",
            300,
        ),
        field_area(
            "cfg-vm",
            &tr(messages, "config.vm_options"),
            &config.options.vm_options,
            &tr(messages, "config.vm_placeholder"),
            2,
        ),
        field_area(
            "cfg-args",
            &tr(messages, "config.program_args"),
            &config.options.args,
            &tr(messages, "config.args_placeholder"),
            2,
        ),
        field_text(
            "cfg-profiles",
            &tr(messages, "config.active_profiles"),
            &config.options.active_profiles_text(),
            &tr(messages, "config.active_profiles_placeholder"),
        ),
        muted(tr(messages, "config.active_profiles_hint")),
        separator(),
        group_title(tr(messages, "config.run_options_group")),
        two_columns(
            field_dropdown(
                "cfg-on-update",
                &tr(messages, "config.on_update"),
                &[
                    tr(messages, "config.on_update_menu"),
                    tr(messages, "config.on_update_restart"),
                    tr(messages, "config.on_update_none"),
                ],
                ON_UPDATE_VALUES
                    .iter()
                    .position(|value| *value == config.options.on_update)
                    .unwrap_or(0),
            ),
            field_dropdown(
                "cfg-on-defocus",
                &tr(messages, "config.on_defocus"),
                &[
                    tr(messages, "config.on_defocus_none"),
                    tr(messages, "config.on_defocus_restart"),
                ],
                ON_DEFOCUS_VALUES
                    .iter()
                    .position(|value| *value == config.options.on_defocus)
                    .unwrap_or(0),
            ),
        ),
        muted(tr(messages, "config.on_defocus_hint")),
        field_dropdown(
            "cfg-jre",
            &tr(messages, "config.jre"),
            &jre_options(messages),
            jre_options(messages)
                .iter()
                .position(|label| label == &config.options.jre)
                .unwrap_or(0),
        ),
    ];

    if !config.is_default {
        fields.push(field_dropdown(
            "cfg-service",
            &tr(messages, "config.service"),
            &state
                .apps
                .iter()
                .map(|each| each.name.clone())
                .collect::<Vec<_>>(),
            state
                .apps
                .iter()
                .position(|each| each.id == config.service_id)
                .unwrap_or(0),
        ));
    }

    fields.push(separator());
    fields.push(muted(tr(messages, "config.preview")));
    fields.push(preview_node_for_options(
        app,
        &state.settings,
        &config.options,
        "cfg-preview",
        messages,
    ));
    fields.push(status_text(state, app, messages));
    fields.push(row(
        Some("cfg-actions"),
        8,
        vec![
            empty_slot(),
            button(
                "cfg-cancel",
                &tr(messages, "config.cancel"),
                None,
                false,
                false,
            ),
            button(
                "cfg-apply",
                &tr(messages, "config.apply"),
                None,
                false,
                false,
            ),
            button("cfg-ok", &tr(messages, "config.ok"), None, true, false),
        ],
    ));

    let right = column(Some("cfg-right-form"), 8, fields);
    row(Some("cfg-split"), 16, vec![left_list, right])
}

fn status_text(state: &State, app: &App, messages: &Messages) -> Value {
    let body = dashboard::status_text(state, app, messages);
    let tone = match state.processes.get(&app.id).map(|process| process.phase) {
        Some(Phase::Running) => "success",
        Some(Phase::Starting) => "info",
        Some(Phase::Failed) => "error",
        Some(Phase::Exited) => "warning",
        _ => return json!({ "type": "text", "id": "cfg-status", "muted": true, "text": body }),
    };
    json!({ "type": "text", "id": "cfg-status", "tone": tone, "text": body })
}

pub fn preview_node_for_options(
    app: &App,
    settings: &Settings,
    options: &RunOptions,
    node_id: &str,
    messages: &Messages,
) -> Value {
    let result = preview_command_with_vm(
        app,
        settings,
        &options.selected_profiles,
        &options.extra_profiles,
        &options.args,
        &options.vm_options,
        Platform::current(),
    );
    match result {
        Ok(display) => code(Some(node_id), &display, "sh", PREVIEW_LIMIT),
        Err(error) => code(Some(node_id), &error.message(messages), "", PREVIEW_LIMIT),
    }
}
