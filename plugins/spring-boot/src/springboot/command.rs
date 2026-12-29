//! Run option validation and Maven/Gradle command construction.

use super::config::is_valid_profile;
use super::model::{App, BuildSystem, CommandKind, LaunchSpec, OptionError, Platform, Settings};
use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

pub const POWERSHELL_SCRIPT: &str = "$ErrorActionPreference = 'Stop'; $p = $env:SPRING_BOOT_TOOLS_PROGRAM; $a = @(); if ($env:SPRING_BOOT_TOOLS_ARGS) { $a = @($env:SPRING_BOOT_TOOLS_ARGS | ConvertFrom-Json) }; & $p @a; exit $LASTEXITCODE";

static ARG_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9._-]*$").unwrap());
static ARG_VALUE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._:/,@+\-]*$").unwrap());
static SAFE_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_./:=+,@%-]+$").unwrap());

pub fn parse_profile_names<I, S>(values: I) -> Result<Vec<String>, OptionError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut names: Vec<String> = Vec::new();
    for value in values {
        for raw in value.as_ref().split(',') {
            let name = raw.trim();
            if name.is_empty() {
                continue;
            }
            if !is_valid_profile(name) {
                return Err(OptionError::InvalidProfile(name.to_owned()));
            }
            if !names.iter().any(|existing| existing == name) {
                names.push(name.to_owned());
            }
        }
    }
    if names.len() > 32 {
        return Err(OptionError::TooManyProfiles);
    }
    Ok(names)
}

pub fn parse_args_text(text: &str) -> Result<Vec<String>, OptionError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let tokens = shlex::split(text).ok_or_else(|| OptionError::InvalidQuoting(text.to_owned()))?;
    if tokens.len() > 64 {
        return Err(OptionError::TooManyArguments);
    }
    let mut result = Vec::with_capacity(tokens.len());
    for token in tokens {
        if token.len() > 512 || !token.starts_with("--") {
            return Err(OptionError::ArgumentPrefix(token));
        }
        let body = &token[2..];
        let (key, sep, value) = body
            .split_once('=')
            .map(|(key, value)| (key, true, value))
            .unwrap_or((body, false, ""));
        if !ARG_NAME.is_match(key) {
            return Err(OptionError::ArgumentName(token));
        }
        if key == "spring.profiles.active" {
            return Err(OptionError::ProfilesViaField);
        }
        if sep && !ARG_VALUE.is_match(value) {
            return Err(OptionError::ArgumentValue(token));
        }
        result.push(token);
    }
    Ok(result)
}

pub fn parse_vm_options_text(text: &str) -> Result<Vec<String>, OptionError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let tokens = shlex::split(text).ok_or_else(|| OptionError::InvalidQuoting(text.to_owned()))?;
    if tokens.len() > 64 {
        return Err(OptionError::TooManyArguments);
    }
    let mut result = Vec::new();
    for token in tokens {
        if token.len() > 512 || !token.starts_with('-') {
            return Err(OptionError::ArgumentPrefix(token));
        }
        let body = token.trim_start_matches('-');
        let (key, sep, value) = body
            .split_once('=')
            .map(|(key, value)| (key, true, value))
            .unwrap_or((body, false, ""));
        if !ARG_NAME.is_match(key) {
            return Err(OptionError::ArgumentName(token));
        }
        if sep && !ARG_VALUE.is_match(value) {
            return Err(OptionError::ArgumentValue(token));
        }
        result.push(token);
    }
    Ok(result)
}

pub fn prepare_run_options(
    settings: &Settings,
    selected_profiles: &[String],
    extra_profiles: &str,
    args_text: &str,
) -> Result<(Vec<String>, Vec<String>), OptionError> {
    prepare_run_options_with_vm(settings, selected_profiles, extra_profiles, args_text, "")
        .map(|(p, a, _)| (p, a))
}

type PreparedRunOptions = (Vec<String>, Vec<String>, Vec<String>);

pub fn prepare_run_options_with_vm(
    settings: &Settings,
    selected_profiles: &[String],
    extra_profiles: &str,
    args_text: &str,
    vm_text: &str,
) -> Result<PreparedRunOptions, OptionError> {
    let mut candidates = selected_profiles.to_vec();
    candidates.push(extra_profiles.to_owned());
    let mut profiles = parse_profile_names(candidates)?;
    if profiles.is_empty() {
        profiles = parse_profile_names([settings.default_profiles.as_str()])?;
    }
    let mut args = parse_args_text(args_text)?;
    if args.is_empty() {
        args = parse_args_text(&settings.default_args)?;
    }
    let vm = parse_vm_options_text(vm_text)?;
    Ok((profiles, args, vm))
}

pub fn preview_command(
    app: &App,
    settings: &Settings,
    selected_profiles: &[String],
    extra_profiles: &str,
    args_text: &str,
    platform: Platform,
) -> Result<String, OptionError> {
    preview_command_with_vm(
        app,
        settings,
        selected_profiles,
        extra_profiles,
        args_text,
        "",
        platform,
    )
}

pub fn preview_command_with_vm(
    app: &App,
    settings: &Settings,
    selected_profiles: &[String],
    extra_profiles: &str,
    args_text: &str,
    vm_text: &str,
    platform: Platform,
) -> Result<String, OptionError> {
    let (profiles, args, vm) = prepare_run_options_with_vm(
        settings,
        selected_profiles,
        extra_profiles,
        args_text,
        vm_text,
    )?;
    Ok(launch_spec_with_vm(
        app,
        settings,
        &profiles,
        &args,
        &vm,
        CommandKind::Run,
        platform,
    )
    .display)
}

struct CommandBase {
    cwd: std::path::PathBuf,
    program: String,
    prefix_args: Vec<String>,
    display_program: String,
    from_wrapper: bool,
}

fn command_base(app: &App, settings: &Settings, kind: CommandKind) -> CommandBase {
    let app_dir = &app.path;
    let wrapper_usable = app.wrapper.is_some() && app.wrapper_dir.is_some();
    match app.build {
        BuildSystem::Maven => {
            let custom = settings.maven_command.trim();
            if !custom.is_empty() {
                return simple_base(app_dir, custom, "mvn");
            }
            if wrapper_usable {
                let wrapper_dir = app.wrapper_dir.clone().unwrap_or_else(|| app_dir.clone());
                let wrapper = app.wrapper.clone().unwrap();
                let mut prefix_args = vec!["-B".to_owned(), "-ntp".to_owned()];
                let relative = app_dir
                    .join("pom.xml")
                    .strip_prefix(&wrapper_dir)
                    .map(|path| path.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                if !relative.is_empty() && relative != "pom.xml" && !relative.starts_with("..") {
                    prefix_args.push("-f".to_owned());
                    prefix_args.push(relative);
                }
                let _ = kind;
                return CommandBase {
                    cwd: wrapper_dir.clone(),
                    program: wrapper.to_string_lossy().into_owned(),
                    display_program: display_program(&wrapper, &wrapper_dir),
                    prefix_args,
                    from_wrapper: true,
                };
            }
            let mut base = simple_base(app_dir, "mvn", "mvn");
            base.prefix_args.insert(0, "-ntp".to_owned());
            base.prefix_args.insert(0, "-B".to_owned());
            base
        }
        BuildSystem::Gradle => {
            let custom = settings.gradle_command.trim();
            if !custom.is_empty() {
                return simple_base(app_dir, custom, "gradle");
            }
            if wrapper_usable {
                let wrapper_dir = app.wrapper_dir.clone().unwrap_or_else(|| app_dir.clone());
                let wrapper = app.wrapper.clone().unwrap();
                return CommandBase {
                    cwd: wrapper_dir.clone(),
                    program: wrapper.to_string_lossy().into_owned(),
                    display_program: display_program(&wrapper, &wrapper_dir),
                    prefix_args: Vec::new(),
                    from_wrapper: true,
                };
            }
            simple_base(app_dir, "gradle", "gradle")
        }
    }
}

fn simple_base(app_dir: &Path, command: &str, default_program: &str) -> CommandBase {
    let parts = shlex::split(command)
        .unwrap_or_else(|| vec![command.trim().to_owned()])
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    let program = parts
        .first()
        .cloned()
        .unwrap_or_else(|| default_program.to_owned());
    CommandBase {
        cwd: app_dir.to_path_buf(),
        display_program: program.clone(),
        program,
        prefix_args: parts.into_iter().skip(1).collect(),
        from_wrapper: false,
    }
}

/// Show a wrapper relative to the working folder, so the preview reads `./mvnw`.
fn display_program(wrapper: &Path, cwd: &Path) -> String {
    let relative = wrapper.strip_prefix(cwd).unwrap_or(wrapper);
    let text = relative.to_string_lossy();
    if text.contains('/') || text.contains('\\') {
        text.into_owned()
    } else {
        format!("./{text}")
    }
}

fn gradle_task(cwd: &Path, app_dir: &Path, task: &str) -> String {
    match app_dir.strip_prefix(cwd) {
        Ok(relative) if relative.as_os_str().is_empty() => task.to_owned(),
        Ok(relative) => {
            let pieces: Vec<&str> = relative
                .components()
                .filter_map(|component| component.as_os_str().to_str())
                .filter(|piece| !piece.is_empty() && *piece != ".")
                .collect();
            format!(":{}:{}", pieces.join(":"), task)
        }
        Err(_) => task.to_owned(),
    }
}

pub(super) fn build_args_for_run_with_vm(
    app: &App,
    profiles: &[String],
    app_args: &[String],
    vm_options: &[String],
) -> Vec<String> {
    match app.build {
        BuildSystem::Maven => {
            let mut extra = Vec::new();
            if !vm_options.is_empty() {
                extra.push(format!(
                    "-Dspring-boot.run.jvmArguments={}",
                    vm_options.join(" ")
                ));
            }
            if !profiles.is_empty() {
                extra.push(format!("-Dspring-boot.run.profiles={}", profiles.join(",")));
            }
            if !app_args.is_empty() {
                extra.push(format!(
                    "-Dspring-boot.run.arguments={}",
                    app_args.join(" ")
                ));
            }
            extra
        }
        BuildSystem::Gradle => {
            if profiles.is_empty() && app_args.is_empty() && vm_options.is_empty() {
                return Vec::new();
            }
            let mut args = Vec::new();
            if !profiles.is_empty() {
                args.push(format!("--spring.profiles.active={}", profiles.join(",")));
            }
            args.extend(app_args.iter().cloned());
            let mut extra = Vec::new();
            if !args.is_empty() {
                extra.push(format!("--args={}", args.join(" ")));
            }
            extra
        }
    }
}

pub fn launch_spec(
    app: &App,
    settings: &Settings,
    profiles: &[String],
    app_args: &[String],
    kind: CommandKind,
    platform: Platform,
) -> LaunchSpec {
    launch_spec_with_vm(app, settings, profiles, app_args, &[], kind, platform)
}

pub fn launch_spec_with_vm(
    app: &App,
    settings: &Settings,
    profiles: &[String],
    app_args: &[String],
    vm_options: &[String],
    kind: CommandKind,
    platform: Platform,
) -> LaunchSpec {
    let base = command_base(app, settings, kind);
    let mut args = base.prefix_args.clone();
    match kind {
        CommandKind::Build | CommandKind::Test => match app.build {
            BuildSystem::Maven => {
                args.push(if kind == CommandKind::Build {
                    "package".to_owned()
                } else {
                    "test".to_owned()
                });
                if kind == CommandKind::Build {
                    args.push("-DskipTests".to_owned());
                }
            }
            BuildSystem::Gradle => {
                let task = gradle_task(
                    &base.cwd,
                    &app.path,
                    if kind == CommandKind::Build {
                        "build"
                    } else {
                        "test"
                    },
                );
                args.push("--console=plain".to_owned());
                args.push(task);
                if kind == CommandKind::Build {
                    args.push("-x".to_owned());
                    args.push("test".to_owned());
                }
            }
        },
        CommandKind::Run => {
            match app.build {
                BuildSystem::Maven => args.push("spring-boot:run".to_owned()),
                BuildSystem::Gradle => {
                    args.push("--console=plain".to_owned());
                    args.push(gradle_task(&base.cwd, &app.path, "bootRun"));
                }
            }
            args.extend(build_args_for_run_with_vm(
                app, profiles, app_args, vm_options,
            ));
        }
    }
    let display = std::iter::once(base.display_program.clone())
        .chain(args.iter().cloned())
        .map(|part| quote_arg(&part))
        .collect::<Vec<_>>()
        .join(" ");
    let (argv, mut env) = match platform {
        Platform::Windows => windows_plan(&base.program, &args),
        Platform::Unix => unix_plan(app, &base, &args),
    };
    // Gradle's `bootRun` has no `--jvm-args` CLI flag; JAVA_TOOL_OPTIONS is read by
    // the forked JVM (Gradle's JavaExec forks a child JVM for the application).
    if app.build == BuildSystem::Gradle && kind == CommandKind::Run && !vm_options.is_empty() {
        env.insert("JAVA_TOOL_OPTIONS".to_owned(), vm_options.join(" "));
    }
    LaunchSpec {
        argv,
        env,
        cwd: base.cwd,
        display,
    }
}

fn unix_plan(
    app: &App,
    base: &CommandBase,
    args: &[String],
) -> (Vec<String>, BTreeMap<String, String>) {
    let mut program = base.program.clone();
    if program.ends_with(".cmd") || program.ends_with(".bat") {
        program = match app.build {
            BuildSystem::Maven => "mvn".to_owned(),
            BuildSystem::Gradle => "gradle".to_owned(),
        };
    }
    let needs_sh = base.from_wrapper && !is_executable(Path::new(&program));
    let script = if needs_sh {
        "exec sh \"$@\""
    } else {
        "exec \"$@\""
    };
    let mut argv = [
        "sh".to_owned(),
        "-c".to_owned(),
        script.to_owned(),
        "sh".to_owned(),
        program,
    ]
    .to_vec();
    argv.extend(args.iter().cloned());
    (argv, BTreeMap::new())
}

fn windows_plan(program: &str, args: &[String]) -> (Vec<String>, BTreeMap<String, String>) {
    let mut env = BTreeMap::new();
    env.insert("SPRING_BOOT_TOOLS_PROGRAM".to_owned(), program.to_owned());
    env.insert(
        "SPRING_BOOT_TOOLS_ARGS".to_owned(),
        serde_json::to_string(args).unwrap_or_else(|_| "[]".to_owned()),
    );
    let argv = [
        "powershell",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        POWERSHELL_SCRIPT,
    ]
    .iter()
    .map(|part| (*part).to_owned())
    .collect();
    (argv, env)
}

fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && SAFE_WORD.is_match(arg) {
        arg.to_owned()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(_path: &Path) -> bool {
    false
}

pub fn find_app_for_path<'a>(apps: &'a [App], path: &Path) -> Option<&'a App> {
    apps.iter()
        .filter(|app| path == app.path || path.starts_with(&app.path))
        .max_by_key(|app| app.path.as_os_str().len())
}
