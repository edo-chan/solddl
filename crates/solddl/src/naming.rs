use std::collections::HashSet;

use crate::error::{DdlError, Result};

pub fn to_solidity_identifier(input: &str, label: &str) -> Result<String> {
    let identifier = to_camel_case(input, false)?;
    assert_solidity_identifier(&identifier, label)?;
    Ok(identifier)
}

pub fn to_solidity_type_name(input: &str, label: &str) -> Result<String> {
    let identifier = to_camel_case(input, true)?;
    assert_solidity_identifier(&identifier, label)?;
    Ok(identifier)
}

pub fn to_constant_name(input: &str, label: &str) -> Result<String> {
    let words = words_from(input);
    if words.is_empty() {
        return Err(DdlError::new(format!(
            "cannot derive Solidity constant name for {label}"
        )));
    }
    let identifier = words
        .into_iter()
        .map(|word| word.to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join("_");
    assert_solidity_identifier(&identifier, label)?;
    Ok(identifier)
}

pub fn singular_identifier(input: &str, label: &str) -> Result<String> {
    let identifier = to_solidity_identifier(input, label)?;
    if identifier.ends_with("ies") && identifier.len() > 3 {
        return Ok(format!("{}y", &identifier[..identifier.len() - 3]));
    }
    if identifier.ends_with('s') && identifier.len() > 1 {
        return Ok(identifier[..identifier.len() - 1].to_owned());
    }
    Ok(identifier)
}

pub fn field_is_set_name(field_name: &str) -> String {
    format!("{field_name}IsSet")
}

pub fn assert_solidity_identifier(identifier: &str, label: &str) -> Result<()> {
    let mut chars = identifier.chars();
    let Some(first) = chars.next() else {
        return Err(DdlError::new(format!(
            "generated Solidity identifier for {label} is empty"
        )));
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(DdlError::new(format!(
            "generated Solidity identifier for {label} is invalid: \"{identifier}\""
        )));
    }
    if !chars.all(|char| char.is_ascii_alphanumeric() || char == '_') {
        return Err(DdlError::new(format!(
            "generated Solidity identifier for {label} is invalid: \"{identifier}\""
        )));
    }
    if solidity_keywords().contains(&identifier.to_ascii_lowercase().as_str()) {
        return Err(DdlError::new(format!(
            "generated Solidity identifier for {label} is reserved: \"{identifier}\""
        )));
    }
    Ok(())
}

fn to_camel_case(input: &str, upper_first: bool) -> Result<String> {
    let words = words_from(input);
    if words.is_empty() {
        return Err(DdlError::new(format!(
            "cannot derive Solidity identifier from \"{input}\""
        )));
    }

    Ok(words
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let lower = word.to_ascii_lowercase();
            if index == 0 && !upper_first {
                return lower;
            }
            let mut chars = lower.chars();
            let first = chars.next().expect("word is not empty");
            format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
        })
        .collect::<String>())
}

fn words_from(input: &str) -> Vec<String> {
    let mut expanded = String::new();
    let mut previous: Option<char> = None;
    for current in input.chars() {
        if let Some(previous) = previous {
            if (previous.is_ascii_lowercase() || previous.is_ascii_digit())
                && current.is_ascii_uppercase()
            {
                expanded.push(' ');
            }
        }
        expanded.push(current);
        previous = Some(current);
    }

    expanded
        .split(|char: char| !char.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn solidity_keywords() -> HashSet<&'static str> {
    [
        "after",
        "alias",
        "apply",
        "auto",
        "byte",
        "case",
        "catch",
        "constant",
        "copyof",
        "default",
        "define",
        "final",
        "immutable",
        "implements",
        "in",
        "inline",
        "let",
        "macro",
        "match",
        "mutable",
        "null",
        "of",
        "override",
        "partial",
        "promise",
        "reference",
        "relocatable",
        "sealed",
        "sizeof",
        "static",
        "supports",
        "switch",
        "try",
        "typedef",
        "typeof",
        "unchecked",
        "view",
        "virtual",
        "abstract",
        "anonymous",
        "as",
        "assembly",
        "bool",
        "break",
        "bytes",
        "calldata",
        "contract",
        "continue",
        "delete",
        "do",
        "else",
        "emit",
        "enum",
        "error",
        "event",
        "external",
        "fallback",
        "false",
        "for",
        "from",
        "function",
        "if",
        "import",
        "indexed",
        "interface",
        "internal",
        "is",
        "library",
        "mapping",
        "memory",
        "modifier",
        "new",
        "payable",
        "pragma",
        "private",
        "public",
        "pure",
        "receive",
        "return",
        "returns",
        "solidity",
        "storage",
        "struct",
        "throw",
        "true",
        "type",
        "using",
        "while",
    ]
    .into_iter()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::{field_is_set_name, singular_identifier};

    #[test]
    fn builds_presence_field_names() {
        assert_eq!(field_is_set_name("label"), "labelIsSet");
        assert_eq!(field_is_set_name("recoveryAddress"), "recoveryAddressIsSet");
    }

    #[test]
    fn singularizes_common_table_names() {
        assert_eq!(singular_identifier("roles", "table roles").unwrap(), "role");
        assert_eq!(
            singular_identifier("policies", "table policies").unwrap(),
            "policy"
        );
    }
}
