use std::collections::{HashMap, HashSet};

use sqlparser::ast::{
    ColumnOption, CreateTableOptions, DataType, Expr, ObjectName, ObjectNamePart, SchemaName,
    SqlOption, Statement, TableConstraint,
};
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;

use crate::ast::{Column, Nullability, Schema, StorageLayout, Table};
use crate::error::{DdlError, Result};
use crate::naming::{field_is_set_name, to_solidity_identifier};

#[derive(Debug)]
struct RawColumn {
    name: String,
    solidity_type: String,
    inline_primary_key: bool,
    nullability: Option<Nullability>,
}

pub fn parse_schema(source: &str) -> Result<Schema> {
    let dialect = GenericDialect {};
    let statements = Parser::parse_sql(&dialect, source)
        .map_err(|error| DdlError::new(format!("SQL parse error: {error}")))?;

    let mut schema: Option<SchemaHeader> = None;
    let mut tables = Vec::new();

    for statement in statements {
        match statement {
            Statement::CreateSchema {
                schema_name,
                if_not_exists,
                with,
                options,
                default_collate_spec,
                clone,
            } => {
                if schema.is_some() {
                    return Err(DdlError::new("schema must be declared exactly once"));
                }
                if if_not_exists {
                    return Err(DdlError::new(
                        "CREATE SCHEMA IF NOT EXISTS is not supported in v0",
                    ));
                }
                if options.is_some() || default_collate_spec.is_some() || clone.is_some() {
                    return Err(DdlError::new("unsupported CREATE SCHEMA option"));
                }
                schema = Some(parse_schema_header(schema_name, with)?);
            }
            Statement::CreateTable(create_table) => {
                tables.push(parse_table(create_table)?);
            }
            other => {
                return Err(DdlError::new(format!(
                    "unsupported statement in storage DDL: {other}"
                )));
            }
        }
    }

    let schema = schema.ok_or_else(|| DdlError::new("schema must be declared exactly once"))?;
    if tables.is_empty() {
        return Err(DdlError::new("schema must define at least one table"));
    }

    validate_tables(&tables)?;

    Ok(Schema {
        name: schema.name,
        namespace: schema.namespace,
        storage_layout: schema.storage_layout,
        tables,
    })
}

#[derive(Debug)]
struct SchemaHeader {
    name: String,
    namespace: String,
    storage_layout: StorageLayout,
}

fn parse_schema_header(
    schema_name: SchemaName,
    with: Option<Vec<SqlOption>>,
) -> Result<SchemaHeader> {
    let name = match schema_name {
        SchemaName::Simple(name) => single_object_name(&name, "schema name")?,
        _ => {
            return Err(DdlError::new(
                "CREATE SCHEMA authorization forms are not supported",
            ))
        }
    };

    let with = with.ok_or_else(|| {
        DdlError::new("CREATE SCHEMA must include WITH (namespace = ..., storage_layout = ...)")
    })?;
    let options = key_value_options(&with, "CREATE SCHEMA WITH")?;
    let namespace = required_option(&options, "namespace")?;
    let storage_layout = match required_option(&options, "storage_layout")?.as_str() {
        "erc7201" => StorageLayout::Erc7201,
        value => {
            return Err(DdlError::new(format!(
                "unsupported storage_layout \"{value}\"; expected \"erc7201\""
            )))
        }
    };

    let supported = ["namespace", "storage_layout"];
    for key in options.keys() {
        if !supported.contains(&key.as_str()) {
            return Err(DdlError::new(format!(
                "unsupported schema option \"{key}\""
            )));
        }
    }

    Ok(SchemaHeader {
        name,
        namespace,
        storage_layout,
    })
}

fn parse_table(create_table: sqlparser::ast::CreateTable) -> Result<Table> {
    if create_table.if_not_exists {
        return Err(DdlError::new(
            "CREATE TABLE IF NOT EXISTS is not supported in v0",
        ));
    }
    if !matches!(create_table.table_options, CreateTableOptions::None) {
        return Err(DdlError::new(
            "table-level WITH/options are not supported under schema-root erc7201 layout",
        ));
    }
    if create_table.query.is_some()
        || create_table.like.is_some()
        || create_table.clone.is_some()
        || create_table.location.is_some()
    {
        return Err(DdlError::new("unsupported CREATE TABLE option"));
    }

    let table_name = single_object_name(&create_table.name, "table name")?;
    if create_table.columns.is_empty() {
        return Err(DdlError::new(format!(
            "table \"{table_name}\" must define at least one column"
        )));
    }

    let mut raw_columns = Vec::new();
    for column in create_table.columns {
        raw_columns.push(parse_column(&table_name, column)?);
    }
    assert_unique_columns(&table_name, &raw_columns)?;

    let table_primary_key = parse_table_primary_key(&table_name, &create_table.constraints)?;
    let inline_primary_key = raw_columns
        .iter()
        .filter(|column| column.inline_primary_key)
        .map(|column| column.name.clone())
        .collect::<Vec<_>>();

    if !inline_primary_key.is_empty() && !table_primary_key.is_empty() {
        return Err(DdlError::new(format!(
            "table \"{table_name}\" cannot mix inline and table-level PRIMARY KEY definitions"
        )));
    }
    if inline_primary_key.len() > 1 {
        return Err(DdlError::new(format!(
            "table \"{table_name}\" has multiple inline PRIMARY KEY columns; use a table-level PRIMARY KEY"
        )));
    }

    let primary_key = if table_primary_key.is_empty() {
        inline_primary_key
    } else {
        table_primary_key
    };
    let primary_key = canonical_primary_key(&table_name, &raw_columns, primary_key)?;

    let primary_key_set = primary_key
        .iter()
        .map(|name| name.to_ascii_lowercase())
        .collect::<HashSet<_>>();
    let mut columns = Vec::new();
    for raw in raw_columns {
        let primary_key = primary_key_set.contains(&raw.name.to_ascii_lowercase());
        if primary_key && raw.nullability == Some(Nullability::Nullable) {
            return Err(DdlError::new(format!(
                "primary key column \"{table_name}.{}\" cannot be nullable",
                raw.name
            )));
        }
        if primary_key && !is_fixed_scalar_key_type(&raw.solidity_type) {
            return Err(DdlError::new(format!(
                "primary key column \"{table_name}.{}\" uses unsupported v0 key type \"{}\"",
                raw.name, raw.solidity_type
            )));
        }
        let nullability = if primary_key {
            Nullability::NotNull
        } else {
            raw.nullability.ok_or_else(|| {
                DdlError::new(format!(
                    "column \"{table_name}.{}\" must explicitly say NULL or NOT NULL",
                    raw.name
                ))
            })?
        };
        columns.push(Column {
            name: raw.name,
            solidity_type: raw.solidity_type,
            nullability,
            primary_key,
        });
    }

    let table = Table {
        name: table_name,
        columns,
        primary_key,
    };
    validate_exists_column(&table)?;
    validate_generated_field_names(&table)?;
    Ok(table)
}

fn parse_column(table_name: &str, column: sqlparser::ast::ColumnDef) -> Result<RawColumn> {
    let name = column.name.value;
    let solidity_type = solidity_type(&column.data_type)?;
    let mut inline_primary_key = false;
    let mut nullability = None;

    for option in column.options {
        match option.option {
            ColumnOption::PrimaryKey(primary_key) => {
                if !primary_key.columns.is_empty()
                    || primary_key.name.is_some()
                    || primary_key.index_name.is_some()
                    || primary_key.index_type.is_some()
                    || !primary_key.index_options.is_empty()
                    || primary_key.characteristics.is_some()
                {
                    return Err(DdlError::new(format!(
                        "unsupported inline PRIMARY KEY option on \"{table_name}.{name}\""
                    )));
                }
                inline_primary_key = true;
            }
            ColumnOption::NotNull => {
                set_nullability(table_name, &name, &mut nullability, Nullability::NotNull)?
            }
            ColumnOption::Null => {
                set_nullability(table_name, &name, &mut nullability, Nullability::Nullable)?
            }
            other => {
                return Err(DdlError::new(format!(
                    "unsupported column constraint on \"{table_name}.{name}\": {other}"
                )));
            }
        }
    }

    Ok(RawColumn {
        name,
        solidity_type,
        inline_primary_key,
        nullability,
    })
}

fn parse_table_primary_key(
    table_name: &str,
    constraints: &[TableConstraint],
) -> Result<Vec<String>> {
    let mut primary_key = Vec::new();
    for constraint in constraints {
        match constraint {
            TableConstraint::PrimaryKey(primary_key_constraint) => {
                if !primary_key.is_empty() {
                    return Err(DdlError::new(format!(
                        "table \"{table_name}\" defines PRIMARY KEY more than once"
                    )));
                }
                if primary_key_constraint.name.is_some()
                    || primary_key_constraint.index_name.is_some()
                    || primary_key_constraint.index_type.is_some()
                    || !primary_key_constraint.index_options.is_empty()
                    || primary_key_constraint.characteristics.is_some()
                {
                    return Err(DdlError::new(format!(
                        "unsupported PRIMARY KEY option in table \"{table_name}\""
                    )));
                }
                for index_column in &primary_key_constraint.columns {
                    match &index_column.column.expr {
                        Expr::Identifier(identifier) => primary_key.push(identifier.value.clone()),
                        expr => {
                            return Err(DdlError::new(format!(
                                "PRIMARY KEY in table \"{table_name}\" must reference columns, found {expr}"
                            )))
                        }
                    }
                }
            }
            other => {
                return Err(DdlError::new(format!(
                    "unsupported table constraint in \"{table_name}\": {other}"
                )));
            }
        }
    }
    Ok(primary_key)
}

fn canonical_primary_key(
    table_name: &str,
    columns: &[RawColumn],
    primary_key: Vec<String>,
) -> Result<Vec<String>> {
    let column_names = columns
        .iter()
        .map(|column| (column.name.to_ascii_lowercase(), column.name.clone()))
        .collect::<HashMap<_, _>>();
    let mut seen = HashSet::new();
    let mut canonical = Vec::new();
    for column_name in primary_key {
        let key = column_name.to_ascii_lowercase();
        let Some(canonical_name) = column_names.get(&key) else {
            return Err(DdlError::new(format!(
                "PRIMARY KEY in table \"{table_name}\" references unknown column \"{column_name}\""
            )));
        };
        if !seen.insert(key) {
            return Err(DdlError::new(format!(
                "PRIMARY KEY in table \"{table_name}\" repeats column \"{column_name}\""
            )));
        }
        canonical.push(canonical_name.clone());
    }
    Ok(canonical)
}

fn assert_unique_columns(table_name: &str, columns: &[RawColumn]) -> Result<()> {
    let mut seen = HashSet::new();
    for column in columns {
        let key = column.name.to_ascii_lowercase();
        if !seen.insert(key) {
            return Err(DdlError::new(format!(
                "table \"{table_name}\" defines duplicate column \"{}\"",
                column.name
            )));
        }
    }
    Ok(())
}

fn validate_tables(tables: &[Table]) -> Result<()> {
    let mut table_names = HashSet::new();
    let mut root_fields = HashSet::new();
    for table in tables {
        if !table_names.insert(table.name.to_ascii_lowercase()) {
            return Err(DdlError::new(format!("duplicate table \"{}\"", table.name)));
        }
        let root_field = to_solidity_identifier(&table.name, &format!("table {}", table.name))?;
        if !root_fields.insert(root_field.clone()) {
            return Err(DdlError::new(format!(
                "generated root field \"{root_field}\" conflicts with another table"
            )));
        }
    }
    Ok(())
}

fn validate_exists_column(table: &Table) -> Result<()> {
    let row_columns = table
        .columns
        .iter()
        .filter(|column| !column.primary_key)
        .collect::<Vec<_>>();
    if table.primary_key.is_empty() {
        if row_columns
            .iter()
            .any(|column| column.name.eq_ignore_ascii_case("exists"))
        {
            return Err(DdlError::new(format!(
                "singleton table \"{}\" cannot declare reserved column \"exists\"",
                table.name
            )));
        }
        return Ok(());
    }

    let Some(first) = row_columns.first() else {
        return Err(DdlError::new(format!(
            "keyed table \"{}\" must declare exists bool NOT NULL as its first non-primary-key column",
            table.name
        )));
    };
    if !first.name.eq_ignore_ascii_case("exists")
        || first.solidity_type != "bool"
        || first.nullability != Nullability::NotNull
    {
        return Err(DdlError::new(format!(
            "keyed table \"{}\" must declare exists bool NOT NULL as its first non-primary-key column",
            table.name
        )));
    }
    for column in row_columns.iter().skip(1) {
        if column.name.eq_ignore_ascii_case("exists") {
            return Err(DdlError::new(format!(
                "keyed table \"{}\" can only use reserved column \"exists\" once",
                table.name
            )));
        }
    }
    Ok(())
}

fn validate_generated_field_names(table: &Table) -> Result<()> {
    let mut fields = HashSet::new();
    for column in table.columns.iter().filter(|column| !column.primary_key) {
        let field =
            to_solidity_identifier(&column.name, &format!("{}.{}", table.name, column.name))?;
        if column.nullability == Nullability::Nullable {
            let is_set = field_is_set_name(&field);
            if !fields.insert(is_set.clone()) {
                return Err(DdlError::new(format!(
                    "generated field \"{is_set}\" in table \"{}\" conflicts with another field",
                    table.name
                )));
            }
        }
        if !fields.insert(field.clone()) {
            return Err(DdlError::new(format!(
                "generated field \"{field}\" in table \"{}\" conflicts with another field",
                table.name
            )));
        }
    }
    Ok(())
}

fn set_nullability(
    table_name: &str,
    column_name: &str,
    target: &mut Option<Nullability>,
    value: Nullability,
) -> Result<()> {
    if target.replace(value).is_some() {
        return Err(DdlError::new(format!(
            "column \"{table_name}.{column_name}\" declares nullability more than once"
        )));
    }
    Ok(())
}

fn solidity_type(data_type: &DataType) -> Result<String> {
    let normalized = data_type
        .to_string()
        .replace(char::is_whitespace, "")
        .to_ascii_lowercase();

    match normalized.as_str() {
        "address" => return Ok("address".to_owned()),
        "bool" | "boolean" => return Ok("bool".to_owned()),
        "string" | "text" => return Ok("string".to_owned()),
        "bytes" => return Ok("bytes".to_owned()),
        "uint" => return Ok("uint256".to_owned()),
        "int" => return Ok("int256".to_owned()),
        _ => {}
    }

    if normalized.starts_with("varchar(") && normalized.ends_with(')') {
        return Ok("string".to_owned());
    }
    if let Some(width) = normalized.strip_prefix("uint") {
        if is_integer_width(width) {
            return Ok(format!("uint{width}"));
        }
    }
    if let Some(width) = normalized.strip_prefix("int") {
        if is_integer_width(width) {
            return Ok(format!("int{width}"));
        }
    }
    if let Some(width) = normalized.strip_prefix("bytes") {
        if is_bytes_width(width) {
            return Ok(format!("bytes{width}"));
        }
    }

    Err(DdlError::new(format!(
        "unsupported column type \"{data_type}\"; use an EVM type like address, bool, uint256, int256, bytes32, bytes, or string"
    )))
}

fn is_fixed_scalar_key_type(solidity_type: &str) -> bool {
    matches!(solidity_type, "address" | "bool")
        || solidity_type
            .strip_prefix("uint")
            .is_some_and(is_integer_width)
        || solidity_type
            .strip_prefix("int")
            .is_some_and(is_integer_width)
        || solidity_type
            .strip_prefix("bytes")
            .is_some_and(is_bytes_width)
}

fn is_integer_width(width: &str) -> bool {
    width
        .parse::<u16>()
        .is_ok_and(|width| (8..=256).contains(&width) && width % 8 == 0)
}

fn is_bytes_width(width: &str) -> bool {
    width
        .parse::<u8>()
        .is_ok_and(|width| (1..=32).contains(&width))
}

fn key_value_options(options: &[SqlOption], label: &str) -> Result<HashMap<String, String>> {
    let mut values = HashMap::new();
    for option in options {
        match option {
            SqlOption::KeyValue { key, value } => {
                let key = key.value.to_ascii_lowercase();
                if values.insert(key.clone(), option_value(value)?).is_some() {
                    return Err(DdlError::new(format!(
                        "{label} declares option \"{key}\" more than once"
                    )));
                }
            }
            other => {
                return Err(DdlError::new(format!(
                    "{label} only supports key-value options, found {other}"
                )));
            }
        }
    }
    Ok(values)
}

fn required_option(options: &HashMap<String, String>, key: &str) -> Result<String> {
    options
        .get(key)
        .cloned()
        .ok_or_else(|| DdlError::new(format!("CREATE SCHEMA WITH must include \"{key}\"")))
}

fn option_value(expr: &Expr) -> Result<String> {
    match expr {
        Expr::Value(value) => value.clone().into_string().ok_or_else(|| {
            DdlError::new(format!(
                "schema option values must be strings or identifiers, found {value}"
            ))
        }),
        Expr::Identifier(identifier) => Ok(identifier.value.clone()),
        other => Err(DdlError::new(format!(
            "schema option values must be strings or identifiers, found {other}"
        ))),
    }
}

fn single_object_name(name: &ObjectName, label: &str) -> Result<String> {
    let [part] = name.0.as_slice() else {
        return Err(DdlError::new(format!(
            "{label} must be a single identifier"
        )));
    };
    match part {
        ObjectNamePart::Identifier(identifier) => Ok(identifier.value.clone()),
        ObjectNamePart::Function(_) => Err(DdlError::new(format!(
            "{label} must be a single identifier"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_schema;
    use crate::ast::Nullability;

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
    fn parses_v0_schema() {
        let schema = parse_schema(SWIG_SCHEMA).unwrap();
        assert_eq!(schema.name, "swig_storage");
        assert_eq!(schema.namespace, "swig.wallet.v1");
        assert_eq!(schema.tables.len(), 2);
        assert_eq!(schema.tables[1].primary_key, ["swig_id", "role_id"]);
        let label = schema.tables[1]
            .columns
            .iter()
            .find(|column| column.name == "label")
            .unwrap();
        assert_eq!(label.nullability, Nullability::Nullable);
    }

    #[test]
    fn rejects_missing_schema() {
        let error = parse_schema("CREATE TABLE t (id uint256 PRIMARY KEY, exists bool NOT NULL);")
            .unwrap_err();
        assert!(error.to_string().contains("schema must be declared"));
    }

    #[test]
    fn rejects_missing_nullability() {
        let error = parse_schema(
            r#"
            CREATE SCHEMA s WITH (namespace = 's', storage_layout = 'erc7201');
            CREATE TABLE t (
              id uint256 PRIMARY KEY,
              exists bool NOT NULL,
              value uint256
            );
            "#,
        )
        .unwrap_err();
        assert!(error
            .to_string()
            .contains("must explicitly say NULL or NOT NULL"));
    }

    #[test]
    fn rejects_table_options() {
        let error = parse_schema(
            r#"
            CREATE SCHEMA s WITH (namespace = 's', storage_layout = 'erc7201');
            CREATE TABLE t (
              id uint256 PRIMARY KEY,
              exists bool NOT NULL
            ) WITH (slot = 's.t');
            "#,
        )
        .unwrap_err();
        assert!(error.to_string().contains("table-level WITH/options"));
    }

    #[test]
    fn rejects_dynamic_primary_keys() {
        let error = parse_schema(
            r#"
            CREATE SCHEMA s WITH (namespace = 's', storage_layout = 'erc7201');
            CREATE TABLE t (
              id string PRIMARY KEY,
              exists bool NOT NULL
            );
            "#,
        )
        .unwrap_err();
        assert!(error.to_string().contains("unsupported v0 key type"));
    }

    #[test]
    fn rejects_missing_exists_on_keyed_table() {
        let error = parse_schema(
            r#"
            CREATE SCHEMA s WITH (namespace = 's', storage_layout = 'erc7201');
            CREATE TABLE t (
              id uint256 PRIMARY KEY,
              value uint256 NOT NULL
            );
            "#,
        )
        .unwrap_err();
        assert!(error.to_string().contains("exists bool NOT NULL"));
    }

    #[test]
    fn rejects_nullable_presence_field_collision() {
        let error = parse_schema(
            r#"
            CREATE SCHEMA s WITH (namespace = 's', storage_layout = 'erc7201');
            CREATE TABLE t (
              id uint256 PRIMARY KEY,
              exists bool NOT NULL,
              label string NULL,
              label_is_set bool NOT NULL
            );
            "#,
        )
        .unwrap_err();
        assert!(error.to_string().contains("conflicts"));
    }
}
