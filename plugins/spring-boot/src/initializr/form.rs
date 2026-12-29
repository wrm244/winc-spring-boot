//! Validated Spring Initializr form state, request parameters and browser URLs.

use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;
use url::form_urlencoded;
use winc_plugin::Messages;

pub const DEFAULT_SERVER: &str = "https://start.spring.io";

static JAVA_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)*$").unwrap());
static ARTIFACT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]*$").unwrap());
static SAFE_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._+-]+$").unwrap());
static DEPENDENCY_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9._-]*$").unwrap());
static TYPE_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9-]*$").unwrap());

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InitError {
    InvalidUrl(String),
    InvalidArtifact(String),
    InvalidGroup(String),
    InvalidPackage(String),
    InvalidName(String),
    InvalidType(String),
    InvalidVersion(String),
    InvalidDependency(String),
    TooManyDependencies,
    Http(String),
    TargetExists(String),
    Archive(String),
}

impl InitError {
    pub fn message(&self, messages: &Messages) -> String {
        let (key, detail) = match self {
            Self::InvalidUrl(detail) => ("init.error.url", detail.as_str()),
            Self::InvalidArtifact(detail) => ("init.error.artifact", detail.as_str()),
            Self::InvalidGroup(detail) => ("init.error.group", detail.as_str()),
            Self::InvalidPackage(detail) => ("init.error.package", detail.as_str()),
            Self::InvalidName(detail) => ("init.error.name", detail.as_str()),
            Self::InvalidType(detail) => ("init.error.type", detail.as_str()),
            Self::InvalidVersion(detail) => ("init.error.version", detail.as_str()),
            Self::InvalidDependency(detail) => ("init.error.dependency", detail.as_str()),
            Self::TooManyDependencies => ("init.error.too_many_deps", ""),
            Self::Http(detail) => ("init.error.http", detail.as_str()),
            Self::TargetExists(detail) => ("init.error.target_exists", detail.as_str()),
            Self::Archive(detail) => ("init.error.archive", detail.as_str()),
        };
        messages.format(key, &[("item", detail)])
    }
}

#[derive(Clone, Debug)]
pub struct Form {
    pub group: String,
    pub artifact: String,
    pub name: String,
    pub package: String,
    pub description: String,
    pub type_id: String,
    pub java_version: String,
    pub boot_version: String,
    pub packaging: String,
    parent_folder: String,
    pub open_new_window: bool,
}

impl Form {
    pub fn new(workspace: Option<&Path>) -> Self {
        let mut form = Self {
            group: "com.example".to_owned(),
            artifact: "demo".to_owned(),
            name: "demo".to_owned(),
            package: "com.example.demo".to_owned(),
            description: "Demo project for Spring Boot".to_owned(),
            type_id: "maven-project".to_owned(),
            java_version: "17".to_owned(),
            boot_version: String::new(),
            packaging: "jar".to_owned(),
            parent_folder: String::new(),
            open_new_window: true,
        };
        if let Some(workspace) = workspace {
            form.parent_folder = workspace.to_string_lossy().into_owned();
        }
        form
    }

    pub fn reset(&mut self, workspace: Option<&Path>) {
        let parent = self.parent_folder.clone();
        let new_window = self.open_new_window;
        *self = Self::new(workspace);
        if !parent.trim().is_empty() {
            self.parent_folder = parent;
        }
        self.open_new_window = new_window;
    }

    pub fn ensure_parent(&mut self, workspace: Option<&Path>) {
        if !self.parent_folder.trim().is_empty() {
            return;
        }
        let fallback = workspace
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from))
            .or_else(|| std::env::current_dir().ok());
        if let Some(path) = fallback {
            self.parent_folder = path.to_string_lossy().into_owned();
        }
    }

    pub fn parent_folder(&self) -> &str {
        self.parent_folder.trim()
    }

    pub fn set_parent_folder(&mut self, value: &str) {
        self.parent_folder = value.to_owned();
    }

    pub fn validated_parent(&self) -> Result<std::path::PathBuf, InitError> {
        let raw = self.parent_folder.trim();
        if raw.is_empty() {
            return Err(InitError::Archive("parent folder is empty".to_owned()));
        }
        let path = std::path::PathBuf::from(raw);
        if raw.contains('\0') || raw.chars().any(char::is_control) {
            return Err(InitError::Archive("parent folder is invalid".to_owned()));
        }
        Ok(path)
    }
}

/// Build the ordered query parameters shared by starter.zip and start.spring.io.
pub fn request_params(
    form: &Form,
    dependencies: &std::collections::BTreeSet<String>,
) -> Result<Vec<(String, String)>, InitError> {
    let group = form.group.trim();
    if group.len() > 120 || !JAVA_NAME.is_match(group) {
        return Err(InitError::InvalidGroup(group.to_owned()));
    }
    let artifact = form.artifact.trim();
    if artifact.is_empty()
        || artifact.len() > 100
        || !artifact.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !ARTIFACT.is_match(artifact)
        || artifact.eq(".")
        || artifact.eq("..")
    {
        return Err(InitError::InvalidArtifact(artifact.to_owned()));
    }
    let name = form.name.trim();
    if name.is_empty() || name.len() > 200 || name.chars().any(char::is_control) {
        return Err(InitError::InvalidName(name.to_owned()));
    }
    let package = form.package.trim();
    let package = if package.is_empty() {
        let sanitized: String = artifact
            .to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        format!(
            "{group}.{}",
            if sanitized.is_empty() {
                "demo"
            } else {
                &sanitized
            }
        )
    } else {
        package.to_owned()
    };
    if package.len() > 200 || !JAVA_NAME.is_match(&package) {
        return Err(InitError::InvalidPackage(package));
    }
    let type_id = form.type_id.trim();
    if !TYPE_ID.is_match(type_id) {
        return Err(InitError::InvalidType(type_id.to_owned()));
    }
    if form.java_version.len() > 32 || !SAFE_TOKEN.is_match(&form.java_version) {
        return Err(InitError::InvalidVersion(form.java_version.clone()));
    }
    if !form.boot_version.trim().is_empty()
        && (form.boot_version.len() > 32 || !SAFE_TOKEN.is_match(&form.boot_version))
    {
        return Err(InitError::InvalidVersion(form.boot_version.clone()));
    }
    if !matches!(form.packaging.as_str(), "jar" | "war") {
        return Err(InitError::InvalidType(form.packaging.clone()));
    }
    if dependencies.len() > 64 {
        return Err(InitError::TooManyDependencies);
    }
    for dependency in dependencies {
        if dependency.len() > 80 || !DEPENDENCY_ID.is_match(dependency) {
            return Err(InitError::InvalidDependency(dependency.clone()));
        }
    }
    let mut params: Vec<(String, String)> = vec![
        ("type".to_owned(), type_id.to_owned()),
        ("language".to_owned(), "java".to_owned()),
    ];
    if !form.boot_version.trim().is_empty() {
        params.push((
            "bootVersion".to_owned(),
            form.boot_version.trim().to_owned(),
        ));
    }
    params.extend([
        ("groupId".to_owned(), group.to_owned()),
        ("artifactId".to_owned(), artifact.to_owned()),
        ("name".to_owned(), name.to_owned()),
        ("baseDir".to_owned(), artifact.to_owned()),
    ]);
    let description = form.description.trim();
    if !description.is_empty() {
        params.push((
            "description".to_owned(),
            description.chars().take(300).collect(),
        ));
    }
    params.extend([
        ("packageName".to_owned(), package),
        ("packaging".to_owned(), form.packaging.clone()),
        ("javaVersion".to_owned(), form.java_version.clone()),
    ]);
    if !dependencies.is_empty() {
        params.push((
            "dependencies".to_owned(),
            dependencies.iter().cloned().collect::<Vec<_>>().join(","),
        ));
    }
    Ok(params)
}

/// Validate an Initializr server URL (HTTP or HTTPS only).
pub fn normalize_server_url(raw: &str) -> Result<String, InitError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(InitError::InvalidUrl(raw.to_owned()));
    }
    let candidate = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    };
    let url = url::Url::parse(&candidate).map_err(|_| InitError::InvalidUrl(raw.to_owned()))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(InitError::InvalidUrl(raw.to_owned()));
    }
    let mut base = url.to_string();
    while base.ends_with('/') {
        base.pop();
    }
    Ok(base)
}

fn encode(params: &[(String, String)]) -> String {
    let mut serializer = form_urlencoded::Serializer::new(String::new());
    for (key, value) in params {
        serializer.append_pair(key, value);
    }
    serializer.finish()
}

pub fn download_url(base: &str, params: &[(String, String)]) -> Result<String, InitError> {
    let base = normalize_server_url(base)?;
    Ok(format!("{base}/starter.zip?{}", encode(params)))
}

pub fn explore_url(base: &str, params: &[(String, String)]) -> Result<String, InitError> {
    let base = normalize_server_url(base)?;
    Ok(format!("{base}/#!{}", encode(params)))
}

pub fn metadata_url(base: &str) -> Result<String, InitError> {
    let base = normalize_server_url(base)?;
    Ok(format!("{base}/metadata/client"))
}
