//! Maven POM reading. Only the parts needed to recognise a Spring Boot application
//! and its build details are kept.

use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub(super) struct PomPlugin {
    pub artifact: String,
    pub version: String,
    pub main_class: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct PomInfo {
    pub group_id: String,
    pub artifact: String,
    pub version: String,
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
    /// Resolve Maven placeholders in `<name>` and fall back to the artifact id or folder.
    pub fn display_name(
        &self,
        directory: &std::path::Path,
        inherited: &BTreeMap<String, String>,
    ) -> String {
        let mut context = inherited.clone();
        context.extend(self.properties.clone());
        let version = if self.version.trim().is_empty() {
            self.parent_version.trim()
        } else {
            self.version.trim()
        };
        let artifact = self.artifact.trim();
        for (key, value) in [
            ("project.groupId", self.group_id_or_parent(inherited)),
            ("project.artifactId", artifact.to_owned()),
            ("project.version", version.to_owned()),
            ("project.name", artifact.to_owned()),
            ("project.parent.groupId", self.parent_group.clone()),
            ("project.parent.artifactId", self.parent_artifact.clone()),
            ("project.parent.version", self.parent_version.clone()),
            ("artifactId", artifact.to_owned()),
            ("version", version.to_owned()),
            ("name", artifact.to_owned()),
            (
                "revision",
                context.get("revision").cloned().unwrap_or_default(),
            ),
        ] {
            context
                .entry(key.to_owned())
                .or_insert_with(|| value.trim().to_owned());
        }
        let raw = if self.name.trim().is_empty() {
            artifact.to_owned()
        } else {
            self.name.trim().to_owned()
        };
        let resolved = resolve_maven_placeholders(&raw, &context, 0);
        let resolved = resolved.trim();
        if !resolved.is_empty() && !resolved.contains("${") {
            return resolved.to_owned();
        }
        if !artifact.is_empty() && !artifact.contains("${") {
            return artifact.to_owned();
        }
        directory
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("app")
            .to_owned()
    }

    fn group_id_or_parent(&self, inherited: &BTreeMap<String, String>) -> String {
        if !self.group_id.trim().is_empty() {
            return self.group_id.clone();
        }
        inherited
            .get("project.groupId")
            .cloned()
            .unwrap_or_else(|| self.parent_group.clone())
    }
}

fn resolve_maven_placeholders(
    value: &str,
    context: &BTreeMap<String, String>,
    depth: usize,
) -> String {
    if depth > 4 || !value.contains("${") {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = &after[..end];
        if let Some(found) = context.get(key.trim()) {
            if found.contains("${") && depth < 4 {
                out.push_str(&resolve_maven_placeholders(found, context, depth + 1));
            } else {
                out.push_str(found);
            }
        } else {
            out.push_str("${");
            out.push_str(key);
            out.push('}');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

pub(super) fn parse_pom(text: &str) -> Option<PomInfo> {
    let document = roxmltree::Document::parse(text).ok()?;
    let root = document.root_element();
    if root.tag_name().name() != "project" {
        return None;
    }
    let mut info = PomInfo {
        group_id: child_text(root, "groupId"),
        artifact: child_text(root, "artifactId"),
        version: child_text(root, "version"),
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

pub(super) fn boot_version(info: &PomInfo, inherited: &BTreeMap<String, String>) -> String {
    let mut context = inherited.clone();
    context.extend(info.properties.clone());
    context.insert("project.version".to_owned(), info.version.clone());
    context.insert(
        "revision".to_owned(),
        context.get("revision").cloned().unwrap_or_default(),
    );
    let mut version = if info.parent_artifact == "spring-boot-starter-parent" {
        info.parent_version.clone()
    } else {
        String::new()
    };
    if version.is_empty()
        && let Some(plugin) = info.plugins.iter().find(|plugin| {
            plugin.artifact == "spring-boot-maven-plugin" && !plugin.version.is_empty()
        })
    {
        version = plugin.version.clone();
    }
    if version.is_empty() {
        version = info
            .properties
            .get("spring-boot.version")
            .or_else(|| info.properties.get("spring.boot.version"))
            .cloned()
            .unwrap_or_default();
    }
    version = resolve_maven_placeholders(&version, &context, 0);
    if (version.is_empty() || version.contains("${"))
        && let Some(fallback) = inherited
            .get("spring.boot.version")
            .or_else(|| inherited.get("spring-boot.version"))
    {
        version = resolve_maven_placeholders(fallback, &context, 0);
    }
    if version.contains("${") {
        version.clear();
    }
    version
}

fn child<'a, 'i>(node: roxmltree::Node<'a, 'i>, name: &str) -> Option<roxmltree::Node<'a, 'i>> {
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
