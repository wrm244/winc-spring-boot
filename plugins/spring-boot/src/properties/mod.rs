//! Spring Boot configuration property completion for `.properties` and YAML files.

mod catalog;
mod complete;
mod document;
mod properties_file;
mod yaml;

#[cfg(test)]
mod tests;

pub use catalog::{
    Catalog, CatalogView, ProjectMetadata, Property, catalog, read_project_metadata,
};
pub use complete::Completion;
pub use document::FollowedDoc;

/// Complete at a 1-based line and column using the document's language id.
pub fn complete(
    base: &Catalog,
    overlay: &ProjectMetadata,
    language: &str,
    text: &str,
    line: usize,
    column: usize,
) -> Completion {
    let view = CatalogView::new(base, overlay);
    match language {
        "properties" => properties_file::complete(&view, text, line, column),
        "yaml" => yaml::complete(&view, text, line, column),
        _ => Completion::empty(),
    }
}
