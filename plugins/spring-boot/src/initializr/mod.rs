//! Creating Spring Boot projects with Spring Initializr.

mod archive;
mod form;
mod metadata;
#[cfg(test)]
mod tests;

pub use archive::{Generated, download_starter, extract_starter};
pub use form::{
    DEFAULT_SERVER, Form, InitError, download_url, explore_url, normalize_server_url,
    request_params,
};
pub use metadata::{
    Category, Choice, Dependency, Metadata, fetch_metadata, java_choices, packaging_choices,
    parse_metadata, type_choices,
};
