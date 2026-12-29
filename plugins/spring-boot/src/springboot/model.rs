//! Data types shared by the Spring Boot domain modules.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use winc_plugin::Messages;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Unix,
    Windows,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildSystem {
    Maven,
    Gradle,
}

impl BuildSystem {
    pub fn label(self) -> &'static str {
        match self {
            Self::Maven => "Maven",
            Self::Gradle => "Gradle",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandKind {
    Run,
    Build,
    Test,
}

/// Plugin settings that affect local commands and remote services.
#[derive(Clone, Debug)]
pub struct Settings {
    pub maven_command: String,
    pub gradle_command: String,
    pub default_profiles: String,
    pub default_args: String,
    pub actuator_url: String,
    pub initializr_url: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            maven_command: String::new(),
            gradle_command: String::new(),
            default_profiles: String::new(),
            default_args: String::new(),
            actuator_url: String::new(),
            initializr_url: "https://start.spring.io".to_owned(),
        }
    }
}

impl Settings {
    pub fn from_json(value: &Value) -> Self {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let initializr = text("initializrUrl");
        Self {
            maven_command: text("mavenCommand"),
            gradle_command: text("gradleCommand"),
            default_profiles: text("defaultProfiles"),
            default_args: text("defaultArgs"),
            actuator_url: text("actuatorUrl"),
            initializr_url: if initializr.is_empty() {
                "https://start.spring.io".to_owned()
            } else {
                initializr
            },
        }
    }
}

/// Validation failures for the run options form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionError {
    InvalidQuoting(String),
    TooManyArguments,
    ArgumentPrefix(String),
    ArgumentName(String),
    ProfilesViaField,
    ArgumentValue(String),
    InvalidProfile(String),
    TooManyProfiles,
}

impl OptionError {
    pub fn message(&self, messages: &Messages) -> String {
        let (key, detail) = match self {
            Self::InvalidQuoting(detail) => ("run.error.quoting", detail.as_str()),
            Self::TooManyArguments => ("run.error.too_many_args", ""),
            Self::ArgumentPrefix(detail) => ("run.error.arg_prefix", detail.as_str()),
            Self::ArgumentName(detail) => ("run.error.arg_name", detail.as_str()),
            Self::ProfilesViaField => ("run.error.profiles_via_field", ""),
            Self::ArgumentValue(detail) => ("run.error.arg_value", detail.as_str()),
            Self::InvalidProfile(detail) => ("run.error.profile", detail.as_str()),
            Self::TooManyProfiles => ("run.error.too_many_profiles", ""),
        };
        messages.format(key, &[("item", detail)])
    }
}

#[derive(Clone, Debug, Default)]
pub struct ConfigData {
    /// Base configuration, lower precedence first.
    pub base: BTreeMap<String, String>,
    /// Configuration from `application-<profile>.*` and `bootstrap-<profile>.*`.
    pub profiles: BTreeMap<String, BTreeMap<String, String>>,
    pub files: Vec<String>,
    pub profile_names: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EffectiveConfig {
    pub profiles: Vec<String>,
    pub app_port: Option<u16>,
    pub management_port: Option<u16>,
    pub context_path: String,
    pub actuator_base_path: String,
    pub app_url: Option<String>,
    pub actuator_url: Option<String>,
    pub spring_app_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MainClass {
    pub class: String,
    pub file: PathBuf,
    pub line: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct App {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub build: BuildSystem,
    pub packaging: String,
    pub boot_version: String,
    pub main_class: Option<MainClass>,
    pub wrapper_dir: Option<PathBuf>,
    pub wrapper: Option<PathBuf>,
    pub config_data: ConfigData,
    pub profiles: Vec<String>,
    pub config_files: Vec<String>,
    pub dependencies: Vec<String>,
    /// Effective configuration with the application's own active profiles and no CLI args.
    pub config: EffectiveConfig,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSpec {
    pub argv: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
    pub display: String,
}
