//! Maven POM reading. Only the parts needed to recognise a Spring Boot application
//! and its build details are kept.

use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub(super) struct PomPlugin {
    pub group: String,
    pub artifact: String,
    pub version: String,
    pub main_class: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct PomInfo {
    pub artifact: String,
    pub name: String,
    pub packaging: String,
    pub parent_group: String,
    pub parent_artifact: String,
    pub parent_version: String,
    pub properties: BTreeMap<String, String>,
    /// `(groupId, artifactId)` pairs of direct dependencies.
    pub dependencies: Vec<(String, String)>,
    pub plugins: Vec<PomPlugin>,
    pub start_class: String,
}

impl PomInfo {
    pub fn display_name(&self, directory: &std::path::Path) -> String {
        if !self.name.is_empty() {
            self.name.clone()
        } else if !self.artifact.is_empty() {
            self.artifact.clone()
        } else {
            directory
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("app")
                .to_owned()
        }
    }
}

pub(super) fn parse_pom(text: &str) -> Option<PomInfo> {
    let document = roxmltree::Document::parse(text).ok()?;
    let root = document.root_element();
    if root.tag_name().name() != "project" {
        return None;
    }
    let mut info = PomInfo {
        artifact: child_text(root, "artifactId"),
        name: child_text(root, "name"),
        packaging: child_text(root, "packaging"),
        ..PomInfo::default()
    };
    if info.packaging.is_empty() {
        info.packaging = "jar".to_owned();
    }
    if let Some(parent) = child(root, "parent") {
        info.parent_group = child_text(parent, "groupId");
        info.parent_artifact = child_text(parent, "artifactId");
        info.parent_version = child_text(parent, "version");
    }
    if let Some(properties) = child(root, "properties") {
        for property in properties.children().filter(|node| node.is_element()) {
            info.properties.insert(
                property.tag_name().name().to_owned(),
                element_text(property),
            );
        }
    }
    if let Some(dependencies) = child(root, "dependencies") {
        for dependency in dependencies
            .children()
            .filter(|node| node.is_element() && node.tag_name().name() == "dependency")
        {
            let artifact = child_text(dependency, "artifactId");
            if !artifact.is_empty() {
                info.dependencies
                    .push((child_text(dependency, "groupId"), artifact));
            }
        }
    }
    if let Some(build) = child(root, "build")
        && let Some(plugins) = child(build, "plugins")
    {
        for plugin in plugins
            .children()
            .filter(|node| node.is_element() && node.tag_name().name() == "plugin")
        {
            info.plugins.push(PomPlugin {
                group: child_text(plugin, "groupId"),
                artifact: child_text(plugin, "artifactId"),
                version: child_text(plugin, "version"),
                main_class: child(plugin, "configuration")
                    .map(|configuration| child_text(configuration, "mainClass"))
                    .unwrap_or_default(),
            });
        }
    }
    info.start_class = info
        .properties
        .get("start-class")
        .cloned()
        .unwrap_or_default();
    for plugin in &info.plugins {
        if plugin.artifact == "spring-boot-maven-plugin" && !plugin.main_class.is_empty() {
            info.start_class = plugin.main_class.clone();
        }
    }
    Some(info)
}

pub(super) fn is_boot_app(info: &PomInfo) -> bool {
    let parent = info.parent_group == "org.springframework.boot"
        && info.parent_artifact == "spring-boot-starter-parent";
    let starter = info.dependencies.iter().any(|(group, artifact)| {
        (group.is_empty() || group == "org.springframework.boot")
            && artifact.starts_with("spring-boot-starter")
    });
    let plugin = info.plugins.iter().any(|plugin| {
        plugin.artifact == "spring-boot-maven-plugin"
            && (plugin.group.is_empty() || plugin.group == "org.springframework.boot")
    });
    parent || starter || plugin
}

pub(super) fn boot_version(info: &PomInfo) -> String {
    let mut version = if info.parent_artifact == "spring-boot-starter-parent" {
        info.parent_version.clone()
    } else {
        String::new()
    };
    if version.is_empty() {
        if let Some(plugin) = info
            .plugins
            .iter()
            .find(|plugin| plugin.artifact == "spring-boot-maven-plugin" && !plugin.version.is_empty())
        {
            version = plugin.version.clone();
        }
    }
    if version.is_empty() {
        version = info
            .properties
            .get("spring-boot.version")
            .cloned()
            .unwrap_or_default();
    }
    if version.contains("${")
        && let Some(revision) = info.properties.get("revision")
    {
        version = revision.clone();
    }
    version
}

fn child<'a, 'i>(
    node: roxmltree::Node<'a, 'i>,
    name: &str,
) -> Option<roxmltree::Node<'a, 'i>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
}

fn child_text(node: roxmltree::Node<'_, '_>, name: &str) -> String {
    child(node, name).map(element_text).unwrap_or_default()
}

fn element_text(node: roxmltree::Node<'_, '_>) -> String {
    let mut text = String::new();
    for child in node.children() {
        if let Some(value) = child.text() {
            text.push_str(value);
        }
    }
    text.trim().to_owned()
}
