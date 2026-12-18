//! Formula syntax and native execution with optional compatibility adapters.

mod arithmetic;
pub mod bind;
pub mod catalogue;
pub mod config;
mod dates;
pub mod depth;
mod formatting;
pub mod lexer;
pub mod mode;
pub mod names;
pub mod native;
pub mod parser;
mod profile_shape;
pub mod set;
pub mod typed;

/// Where the authoring form writes the `functions:` of its library files.
const COMPILED: &str = "decyra-compiled/formulas/";

/// Whether a bundle file is a formula library: JSON or YAML under
/// `formulas/` (or compiled from the authoring form).
pub fn is_library(path: &str) -> bool {
    let data = std::path::Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        || decyra_model::data_file::is_yaml(path);
    (path.starts_with("formulas/") || path.starts_with(COMPILED)) && data
}

pub use native::help::catalog;
