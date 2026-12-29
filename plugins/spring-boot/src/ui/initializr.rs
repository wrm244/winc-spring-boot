//! The New Spring Boot Project page backed by Spring Initializr.

use super::{
    button, checkbox, clip, code, column, heading, input, muted, row, select_dropdown,
    select_multi, subtle_button, text, tr, trf,
};
use crate::initializr::{
    download_url, java_choices, packaging_choices, request_params, type_choices,
};
use crate::plugin::state::State;
use serde_json::Value;
use winc_plugin::Messages;

const PREVIEW_LIMIT: usize = 1200;

pub fn render(state: &State, messages: &Messages) -> Vec<Value> {
    let form = &state.initializr.form;
    let mut nodes = vec![
        heading(tr(messages, "page.initializr.title")),
        muted(tr(messages, "initializr.description")),
    ];
    if state.initializr.loading_metadata {
        nodes.push(muted(tr(messages, "initializr.metadata.loading")));
    } else if let Some(error) = &state.initializr.metadata_error {
        nodes.push(text(error.message(messages)));
        nodes.push(row(
            None,
            4,
            vec![button(
                "init-retry",
                &tr(messages, "initializr.retry"),
                Some("winc:refresh"),
                false,
                false,
            )],
        ));
    } else if state.initializr.metadata.is_none() {
        nodes.push(row(
            None,
            4,
            vec![button(
                "init-load",
                &tr(messages, "initializr.load"),
                Some("winc:refresh"),
                false,
                false,
            )],
        ));
    }
    // Project fields.
    nodes.push(muted(tr(messages, "initializr.section.project")));
    nodes.push(column(
        None,
        4,
        vec![
            row(
                None,
                4,
                vec![
                    input(
                        "init-group",
                        &tr(messages, "initializr.field.group"),
                        &form.group,
                        "com.example",
                    ),
                    input(
                        "init-artifact",
                        &tr(messages, "initializr.field.artifact"),
                        &form.artifact,
                        "demo",
                    ),
                ],
            ),
            row(
                None,
                4,
                vec![
                    input(
                        "init-name",
                        &tr(messages, "initializr.field.name"),
                        &form.name,
                        "demo",
                    ),
                    input(
                        "init-package",
                        &tr(messages, "initializr.field.package"),
                        &form.package,
                        "com.example.demo",
                    ),
                ],
            ),
            input(
                "init-description",
                &tr(messages, "initializr.field.description"),
                &form.description,
                "Demo project for Spring Boot",
            ),
        ],
    ));
    // Build choices.
    let types = type_choices(state.initializr.metadata.as_ref());
    let type_options: Vec<String> = types.iter().map(|choice| choice.name.clone()).collect();
    let type_selected = types
        .iter()
        .position(|choice| choice.id == form.type_id)
        .unwrap_or(0);
    let java = java_choices(
        state.initializr.metadata.as_ref(),
        &state.initializr.form.java_version,
    );
    let java_options: Vec<String> = java.iter().map(|choice| choice.name.clone()).collect();
    let java_selected = java
        .iter()
        .position(|choice| choice.id == form.java_version)
        .unwrap_or(0);
    let packaging = packaging_choices(state.initializr.metadata.as_ref());
    let packaging_options: Vec<String> =
        packaging.iter().map(|choice| choice.name.clone()).collect();
    let packaging_selected = packaging
        .iter()
        .position(|choice| choice.id == form.packaging)
        .unwrap_or(0);
    let mut boot_options = vec![tr(messages, "initializr.boot.default")];
    let mut boot_selected = 0usize;
    if let Some(metadata) = &state.initializr.metadata {
        for choice in &metadata.boot_versions {
            if choice.id == form.boot_version {
                boot_selected = boot_options.len();
            }
            boot_options.push(choice.name.clone());
        }
    }
    nodes.push(row(
        None,
        4,
        vec![
            select_dropdown(
                "init-build",
                &tr(messages, "initializr.field.build"),
                &type_options,
                Some(type_selected),
            ),
            select_dropdown(
                "init-boot",
                &tr(messages, "initializr.field.boot"),
                &boot_options,
                Some(boot_selected),
            ),
        ],
    ));
    nodes.push(row(
        None,
        4,
        vec![
            select_dropdown(
                "init-java",
                &tr(messages, "initializr.field.java"),
                &java_options,
                Some(java_selected),
            ),
            select_dropdown(
                "init-packaging",
                &tr(messages, "initializr.field.packaging"),
                &packaging_options,
                Some(packaging_selected),
            ),
        ],
    ));
    // Dependencies.
    nodes.push(muted(trf(
        messages,
        "initializr.deps.selected",
        &[("count", &state.initializr.deps.len().to_string())],
    )));
    if !state.initializr.deps.is_empty() {
        nodes.push(muted(clip(
            &state
                .initializr
                .deps
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(","),
            500,
        )));
    }
    if let Some(metadata) = &state.initializr.metadata
        && !metadata.categories.is_empty()
    {
        let category_index = state.initializr.category.min(metadata.categories.len() - 1);
        let category_names: Vec<String> = metadata
            .categories
            .iter()
            .map(|category| category.name.clone())
            .collect();
        nodes.push(select_dropdown(
            "init-category",
            &tr(messages, "initializr.category"),
            &category_names,
            Some(category_index),
        ));
        let category = &metadata.categories[category_index];
        let deps: Vec<String> = category
            .dependencies
            .iter()
            .take(100)
            .map(|dependency| format!("{} ({})", dependency.name, dependency.id))
            .collect();
        if !deps.is_empty() {
            let selected: Vec<usize> = category
                .dependencies
                .iter()
                .take(100)
                .enumerate()
                .filter(|(_, dependency)| state.initializr.deps.contains(&dependency.id))
                .map(|(index, _)| index)
                .collect();
            nodes.push(select_multi(
                "init-deps",
                &tr(messages, "initializr.category_deps"),
                &deps,
                &selected,
            ));
        }
        if category.dependencies.len() > 100 {
            nodes.push(muted(tr(messages, "initializr.category.truncated")));
        }
    }
    let dep_ids: Vec<String> = state.initializr.deps.iter().cloned().collect();
    nodes.push(input(
        "init-dep-ids",
        &tr(messages, "initializr.deps.ids"),
        &dep_ids.join(","),
        "web,data-jpa,actuator",
    ));
    // Destination and actions.
    nodes.push(muted(tr(messages, "initializr.section.destination")));
    let target_hint = if form.artifact.trim().is_empty() {
        String::new()
    } else {
        trf(
            messages,
            "initializr.target",
            &[(
                "path",
                &target_path(form.parent_folder(), form.artifact.trim()),
            )],
        )
    };
    nodes.push(input(
        "init-dest",
        &tr(messages, "initializr.dest"),
        form.parent_folder(),
        &tr(messages, "initializr.dest.placeholder"),
    ));
    if !target_hint.is_empty() {
        nodes.push(muted(target_hint));
    }
    nodes.push(checkbox(
        "init-newwindow",
        &tr(messages, "initializr.new_window"),
        form.open_new_window,
    ));
    nodes.push(row(
        None,
        4,
        vec![
            button(
                "init-generate",
                &tr(messages, "initializr.generate"),
                Some("winc:generate"),
                true,
                state.initializr.generating,
            ),
            button(
                "init-explore",
                &tr(messages, "initializr.explore"),
                Some("winc:link"),
                false,
                false,
            ),
            button(
                "init-download",
                &tr(messages, "initializr.download"),
                Some("winc:download"),
                false,
                false,
            ),
            subtle_button(
                "init-reset",
                &tr(messages, "initializr.reset"),
                None,
                state.initializr.generating,
            ),
        ],
    ));
    if state.initializr.last_generated.is_some() && !state.initializr.generating {
        nodes.push(row(
            None,
            4,
            vec![button(
                "init-open",
                &tr(messages, "initializr.open_folder"),
                Some("winc:open"),
                false,
                false,
            )],
        ));
    }
    if let Some(status) = &state.initializr.status {
        let mut node = text(status.text.clone());
        node["id"] = Value::String("init-status".to_owned());
        nodes.push(node);
    } else if state.initializr.generating {
        nodes.push(muted(tr(messages, "initializr.status.generating")));
    }
    nodes.push(preview_node(state, messages));
    nodes
}

pub fn preview_node(state: &State, messages: &Messages) -> Value {
    let result = request_params(&state.initializr.form, &state.initializr.deps)
        .and_then(|params| download_url(&state.settings.initializr_url, &params));
    match result {
        Ok(url) => code(
            Some("init-url-preview"),
            &format!("GET {url}"),
            "",
            PREVIEW_LIMIT,
        ),
        Err(error) => code(
            Some("init-url-preview"),
            &error.message(messages),
            "",
            PREVIEW_LIMIT,
        ),
    }
}

/// Best-effort display of the folder that Generate will create.
pub fn target_path(parent: &str, artifact: &str) -> String {
    let parent = parent.trim();
    if parent.is_empty() {
        return artifact.to_owned();
    }
    let separator = if parent.contains('\\') && !parent.contains('/') {
        "\\"
    } else {
        "/"
    };
    format!(
        "{}{separator}{artifact}",
        parent.trim_end_matches(['/', '\\'])
    )
}
