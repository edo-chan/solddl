use crate::ast::{Nullability, Schema, StorageLayout, Table};
use crate::error::Result;
use crate::naming::{
    assert_solidity_identifier, field_is_set_name, singular_identifier, to_constant_name,
    to_solidity_identifier, to_solidity_type_name,
};
use crate::slot::erc7201_slot;

#[derive(Debug, Clone, Default)]
pub struct GenerateOptions {
    pub library_name: Option<String>,
    pub pragma: Option<String>,
    pub license: Option<String>,
}

pub fn generate_solidity(schema: &Schema, options: &GenerateOptions) -> Result<String> {
    let library_name = options
        .library_name
        .clone()
        .unwrap_or_else(|| to_solidity_type_name(&schema.name, "schema name").expect("validated"));
    assert_solidity_identifier(&library_name, "library name")?;

    let pragma = options.pragma.as_deref().unwrap_or("^0.8.24");
    let license = options.license.as_deref().unwrap_or("MIT");
    let layout_name = format!("{library_name}Layout");
    assert_solidity_identifier(&layout_name, "layout struct")?;
    let location_constant = format!(
        "{}_LOCATION",
        to_constant_name(&schema.name, &format!("schema {}", schema.name))?
    );
    let location = match schema.storage_layout {
        StorageLayout::Erc7201 => erc7201_slot(&schema.namespace),
    };

    let mut lines = vec![
        format!("// SPDX-License-Identifier: {license}"),
        format!("pragma solidity {pragma};"),
        String::new(),
        format!("library {library_name} {{"),
        format!(
            "    /// @custom:storage-location erc7201:{}",
            escape_comment(&schema.namespace)
        ),
        format!("    struct {layout_name} {{"),
    ];

    for table in &schema.tables {
        let names = table_names(table)?;
        let field_type = if table.primary_key.is_empty() {
            names.singleton_struct
        } else {
            names.table_struct
        };
        lines.push(format!("        {field_type} {};", names.root_field));
    }
    lines.push("    }".to_owned());

    for table in &schema.tables {
        lines.push(String::new());
        if table.primary_key.is_empty() {
            lines.extend(generate_singleton_struct(table)?);
        } else {
            lines.extend(generate_keyed_structs(table)?);
        }
    }

    lines.extend([
        String::new(),
        format!("    bytes32 internal constant {location_constant} = {location};"),
        String::new(),
        format!("    function layout() internal pure returns ({layout_name} storage $) {{"),
        format!("        bytes32 slot = {location_constant};"),
        "        assembly {".to_owned(),
        "            $.slot := slot".to_owned(),
        "        }".to_owned(),
        "    }".to_owned(),
    ]);

    for table in &schema.tables {
        lines.push(String::new());
        if table.primary_key.is_empty() {
            lines.extend(generate_singleton_accessor(table)?);
        } else {
            lines.extend(generate_row_ref(table)?);
        }
    }

    lines.push("}".to_owned());
    lines.push(String::new());
    Ok(lines.join("\n"))
}

#[derive(Debug)]
struct TableNames {
    singleton_struct: String,
    row_struct: String,
    table_struct: String,
    root_field: String,
    ref_function: String,
}

fn table_names(table: &Table) -> Result<TableNames> {
    let type_name = to_solidity_type_name(&table.name, &format!("table {}", table.name))?;
    let root_field = to_solidity_identifier(&table.name, &format!("table {}", table.name))?;
    let singular = singular_identifier(&table.name, &format!("table {}", table.name))?;
    let ref_function = format!("{singular}Ref");
    assert_solidity_identifier(&ref_function, &format!("table {}", table.name))?;
    Ok(TableNames {
        singleton_struct: type_name.clone(),
        row_struct: format!("{type_name}Row"),
        table_struct: format!("{type_name}Table"),
        root_field,
        ref_function,
    })
}

fn generate_singleton_struct(table: &Table) -> Result<Vec<String>> {
    let names = table_names(table)?;
    let mut lines = vec![format!("    struct {} {{", names.singleton_struct)];
    for column in row_columns(table) {
        lines.extend(column_field_lines(table, column)?);
    }
    lines.push("    }".to_owned());
    Ok(lines)
}

fn generate_keyed_structs(table: &Table) -> Result<Vec<String>> {
    let names = table_names(table)?;
    let mut lines = vec![format!("    struct {} {{", names.row_struct)];
    for column in row_columns(table) {
        lines.extend(column_field_lines(table, column)?);
    }
    lines.extend([
        "    }".to_owned(),
        String::new(),
        format!("    struct {} {{", names.table_struct),
        format!(
            "        {} rows;",
            mapping_type(
                &primary_key_columns(table)
                    .iter()
                    .map(|column| column.solidity_type.as_str())
                    .collect::<Vec<_>>(),
                &names.row_struct,
            )
        ),
        "    }".to_owned(),
    ]);
    Ok(lines)
}

fn generate_singleton_accessor(table: &Table) -> Result<Vec<String>> {
    let names = table_names(table)?;
    Ok(vec![
        format!(
            "    function {}() internal view returns ({} storage row) {{",
            names.root_field, names.singleton_struct
        ),
        format!("        row = layout().{};", names.root_field),
        "    }".to_owned(),
    ])
}

fn generate_row_ref(table: &Table) -> Result<Vec<String>> {
    let names = table_names(table)?;
    let key_columns = primary_key_columns(table);
    let params = key_columns
        .iter()
        .map(|column| {
            Ok(format!(
                "{} {}",
                column.solidity_type,
                to_solidity_identifier(&column.name, &format!("{}.{}", table.name, column.name))?
            ))
        })
        .collect::<Result<Vec<_>>>()?
        .join(", ");
    let indexes = key_columns
        .iter()
        .map(|column| {
            Ok(format!(
                "[{}]",
                to_solidity_identifier(&column.name, &format!("{}.{}", table.name, column.name))?
            ))
        })
        .collect::<Result<Vec<_>>>()?
        .join("");

    Ok(vec![
        format!(
            "    function {}({params}) internal view returns ({} storage row) {{",
            names.ref_function, names.row_struct
        ),
        format!("        row = layout().{}.rows{indexes};", names.root_field),
        "    }".to_owned(),
    ])
}

fn column_field_lines(table: &Table, column: &crate::ast::Column) -> Result<Vec<String>> {
    let field = to_solidity_identifier(&column.name, &format!("{}.{}", table.name, column.name))?;
    let mut lines = Vec::new();
    if column.nullability == Nullability::Nullable {
        lines.push(format!("        bool {};", field_is_set_name(&field)));
    }
    lines.push(format!("        {} {};", column.solidity_type, field));
    Ok(lines)
}

fn mapping_type(keys: &[&str], value_type: &str) -> String {
    let Some((first, rest)) = keys.split_first() else {
        return value_type.to_owned();
    };
    format!("mapping({first} => {})", mapping_type(rest, value_type))
}

fn row_columns(table: &Table) -> impl Iterator<Item = &crate::ast::Column> {
    table.columns.iter().filter(|column| !column.primary_key)
}

fn primary_key_columns(table: &Table) -> Vec<&crate::ast::Column> {
    table
        .primary_key
        .iter()
        .filter_map(|primary_key| {
            table
                .columns
                .iter()
                .find(|column| column.name.eq_ignore_ascii_case(primary_key))
        })
        .collect()
}

fn escape_comment(input: &str) -> String {
    input.replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::{generate_solidity, GenerateOptions};
    use crate::parse_schema;

    const SWIG_SCHEMA: &str = r#"
        CREATE SCHEMA swig_storage
        WITH (
          namespace = 'swig.wallet.v1',
          storage_layout = 'erc7201'
        );

        CREATE TABLE swigs (
          swig_id uint256 PRIMARY KEY,
          exists bool NOT NULL,
          created_by address NOT NULL,
          created_at uint64 NOT NULL,
          next_role_id uint32 NOT NULL
        );

        CREATE TABLE roles (
          swig_id uint256,
          role_id uint32,
          exists bool NOT NULL,
          authority address NOT NULL,
          label string NULL,
          created_at uint64 NOT NULL,
          PRIMARY KEY (swig_id, role_id)
        );
    "#;

    #[test]
    fn generates_erc7201_layout_and_refs() {
        let schema = parse_schema(SWIG_SCHEMA).unwrap();
        let solidity = generate_solidity(&schema, &GenerateOptions::default()).unwrap();
        assert!(solidity.contains("/// @custom:storage-location erc7201:swig.wallet.v1"));
        assert!(solidity.contains("struct SwigStorageLayout"));
        assert!(solidity.contains("bytes32 internal constant SWIG_STORAGE_LOCATION = 0x"));
        assert!(solidity.contains("bool labelIsSet;"));
        assert!(solidity.contains("function roleRef(uint256 swigId, uint32 roleId)"));
        assert!(!solidity.contains("uint256 swigId;"));
        assert!(!solidity.contains("uint32 roleId;"));
    }
}
