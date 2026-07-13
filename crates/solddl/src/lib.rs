pub mod ast;
pub mod error;
pub mod generate;
mod lower;
mod naming;
mod slot;

pub use ast::{Column, Nullability, Schema, StorageLayout, Table};
pub use error::{DdlError, Result};
pub use generate::{generate_solidity, GenerateOptions};
pub use lower::parse_schema;

pub fn manifest_json(schema: &Schema) -> Result<String> {
    serde_json::to_string_pretty(schema)
        .map_err(|error| DdlError::new(format!("failed to serialize manifest: {error}")))
}
