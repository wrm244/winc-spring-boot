//! Spring Boot project discovery, configuration reading and launch commands.

mod command;
mod config;
mod discover;
mod gradle;
mod logs;
mod model;
mod pom;
mod sources;

#[cfg(test)]
mod tests;

pub use command::{
    POWERSHELL_SCRIPT, find_app_for_path, launch_spec, launch_spec_with_vm, parse_args_text,
    parse_profile_names, parse_vm_options_text, prepare_run_options, prepare_run_options_with_vm,
    preview_command, preview_command_with_vm,
};
pub use config::{effective_config, parse_properties, parse_yaml_flat};
pub use discover::discover_apps;
pub use logs::{LogAnalysis, analyze_output, strip_ansi, tail};
pub use model::*;
