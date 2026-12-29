//! Gradle build file recognition, limited to the plugin marker and version.

use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Debug, Default)]
pub(super) struct GradleInfo {
    pub plugin: bool,
    pub dependency: bool,
    pub version: String,
}

static PLUGIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"id\s*\(?\s*["']org\.springframework\.boot["']"#).unwrap());
static DEPENDENCY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"["']org\.springframework\.boot:spring-boot-(?:starter|dependencies)[^"']*["']|spring-boot-starter"#,
    )
    .unwrap()
});
static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"id\s*\(?\s*["']org\.springframework\.boot["']\s*\)?\s*version\s*["']([^"']+)["']"#,
    )
    .unwrap()
});
static PROJECT_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"rootProject\.name\s*=\s*["']([^"']+)["']"#).unwrap());
static BLOCK_COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").unwrap());

pub(super) fn parse_gradle(text: &str) -> GradleInfo {
    let without_blocks = BLOCK_COMMENT.replace_all(text, "");
    let cleaned = without_blocks
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n");
    GradleInfo {
        plugin: PLUGIN.is_match(&cleaned),
        dependency: DEPENDENCY.is_match(&cleaned),
        version: VERSION
            .captures(&cleaned)
            .and_then(|captures| captures.get(1))
            .map(|matched| matched.as_str().to_owned())
            .unwrap_or_default(),
    }
}

pub(super) fn settings_project_name(text: &str) -> String {
    PROJECT_NAME
        .captures(text)
        .and_then(|captures| captures.get(1))
        .map(|matched| matched.as_str().trim().to_owned())
        .unwrap_or_default()
}
