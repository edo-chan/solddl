import { ColumnDefinition, DdlError, Schema, SolidityType, TableDefinition } from "./types";

interface IdentifierRead {
  value: string;
  rest: string;
}

const INTEGER_WIDTHS = new Set(
  Array.from({ length: 32 }, (_, index) => String((index + 1) * 8))
);

const BYTES_WIDTHS = new Set(Array.from({ length: 32 }, (_, index) => String(index + 1)));

export function parseSchema(source: string): Schema {
  const statements = splitStatements(stripComments(source));
  const tables = statements.map(parseStatement);
  const seenTables = new Set<string>();

  for (const table of tables) {
    const tableKey = table.name.toLowerCase();
    if (seenTables.has(tableKey)) {
      throw new DdlError(`Duplicate table "${table.name}".`);
    }
    seenTables.add(tableKey);
  }

  return { tables };
}

function parseStatement(statement: string): TableDefinition {
  const match = /^create\s+table\s+(?:if\s+not\s+exists\s+)?/i.exec(statement);
  if (!match) {
    throw new DdlError(`Unsupported statement: ${preview(statement)}.`);
  }

  const bodyStart = findFirstParen(statement, match[0].length);
  if (bodyStart === -1) {
    throw new DdlError(`CREATE TABLE statement is missing a column list: ${preview(statement)}.`);
  }

  const rawName = statement.slice(match[0].length, bodyStart).trim();
  const name = parseIdentifierOnly(rawName, "table name");
  const bodyEnd = findMatchingParen(statement, bodyStart);
  const body = statement.slice(bodyStart + 1, bodyEnd);
  const suffix = statement.slice(bodyEnd + 1).trim();
  const options = parseOptions(suffix);
  const { columns, tablePrimaryKey } = parseTableBody(body, name);
  const primaryKey = mergePrimaryKey(columns, tablePrimaryKey, name);

  return {
    name,
    columns,
    primaryKey,
    options
  };
}

function parseTableBody(body: string, tableName: string): { columns: ColumnDefinition[]; tablePrimaryKey: string[] } {
  const parts = splitTopLevel(body, ",").filter((part) => part.trim().length > 0);
  const columns: ColumnDefinition[] = [];
  let tablePrimaryKey: string[] = [];

  for (const part of parts) {
    const definition = part.trim();
    if (/^primary\s+key\b/i.test(definition)) {
      if (tablePrimaryKey.length > 0) {
        throw new DdlError(`Table "${tableName}" defines PRIMARY KEY more than once.`);
      }
      tablePrimaryKey = parsePrimaryKey(definition, tableName);
      continue;
    }

    columns.push(parseColumn(definition, tableName));
  }

  if (columns.length === 0) {
    throw new DdlError(`Table "${tableName}" must define at least one column.`);
  }

  assertUniqueColumns(columns, tableName);
  return { columns, tablePrimaryKey };
}

function parseColumn(definition: string, tableName: string): ColumnDefinition {
  const identifier = readIdentifier(definition.trim(), "column name");
  const afterName = identifier.rest.trim();
  const typeMatch = /^([A-Za-z][A-Za-z0-9_]*(?:\([0-9,\s]+\))?)/.exec(afterName);

  if (!typeMatch) {
    throw new DdlError(`Column "${identifier.value}" in table "${tableName}" is missing a type.`);
  }

  const type = parseSolidityType(typeMatch[1]);
  let rest = afterName.slice(typeMatch[0].length).trim();
  let primaryKey = false;
  let notNull = false;

  while (rest.length > 0) {
    if (/^primary\s+key\b/i.test(rest)) {
      primaryKey = true;
      rest = rest.replace(/^primary\s+key\b/i, "").trim();
      continue;
    }

    if (/^not\s+null\b/i.test(rest)) {
      notNull = true;
      rest = rest.replace(/^not\s+null\b/i, "").trim();
      continue;
    }

    if (/^null\b/i.test(rest)) {
      rest = rest.replace(/^null\b/i, "").trim();
      continue;
    }

    throw new DdlError(
      `Unsupported column constraint on "${tableName}.${identifier.value}": ${preview(rest)}.`
    );
  }

  return {
    name: identifier.value,
    type,
    primaryKey,
    notNull
  };
}

function parsePrimaryKey(definition: string, tableName: string): string[] {
  const match = /^primary\s+key\s*\(([\s\S]*)\)\s*$/i.exec(definition);
  if (!match) {
    throw new DdlError(`Invalid PRIMARY KEY definition in table "${tableName}".`);
  }

  const columns = splitTopLevel(match[1], ",").map((part) => parseIdentifierOnly(part.trim(), "primary key column"));
  if (columns.length === 0) {
    throw new DdlError(`PRIMARY KEY in table "${tableName}" must name at least one column.`);
  }

  return columns;
}

function mergePrimaryKey(
  columns: ColumnDefinition[],
  tablePrimaryKey: string[],
  tableName: string
): string[] {
  const inlinePrimaryKey = columns.filter((column) => column.primaryKey).map((column) => column.name);

  if (inlinePrimaryKey.length > 0 && tablePrimaryKey.length > 0) {
    throw new DdlError(`Table "${tableName}" cannot mix inline and table-level PRIMARY KEY definitions.`);
  }

  const primaryKey = tablePrimaryKey.length > 0 ? tablePrimaryKey : inlinePrimaryKey;
  const seen = new Set<string>();
  const columnNames = new Map(columns.map((column) => [column.name.toLowerCase(), column.name]));

  for (const columnName of primaryKey) {
    const columnKey = columnName.toLowerCase();
    if (!columnNames.has(columnKey)) {
      throw new DdlError(`PRIMARY KEY in table "${tableName}" references unknown column "${columnName}".`);
    }
    if (seen.has(columnKey)) {
      throw new DdlError(`PRIMARY KEY in table "${tableName}" repeats column "${columnName}".`);
    }
    seen.add(columnKey);
  }

  return primaryKey.map((columnName) => columnNames.get(columnName.toLowerCase()) ?? columnName);
}

function assertUniqueColumns(columns: ColumnDefinition[], tableName: string): void {
  const seen = new Set<string>();

  for (const column of columns) {
    const key = column.name.toLowerCase();
    if (seen.has(key)) {
      throw new DdlError(`Table "${tableName}" defines duplicate column "${column.name}".`);
    }
    seen.add(key);
  }
}

function parseOptions(suffix: string): Record<string, string> {
  if (suffix.length === 0) {
    return {};
  }

  const match = /^with\s*\(([\s\S]*)\)\s*$/i.exec(suffix);
  if (!match) {
    throw new DdlError(`Unsupported CREATE TABLE suffix: ${preview(suffix)}.`);
  }

  const options: Record<string, string> = {};
  for (const option of splitTopLevel(match[1], ",")) {
    const parts = splitTopLevel(option, "=");
    if (parts.length !== 2) {
      throw new DdlError(`Invalid WITH option: ${preview(option)}.`);
    }
    const key = parseIdentifierOnly(parts[0].trim(), "option name");
    options[key] = parseOptionValue(parts[1].trim());
  }

  return options;
}

function parseOptionValue(value: string): string {
  const trimmed = value.trim();
  if (trimmed.startsWith("'") && trimmed.endsWith("'")) {
    return trimmed.slice(1, -1).replace(/''/g, "'");
  }
  if (trimmed.startsWith("\"") && trimmed.endsWith("\"")) {
    return trimmed.slice(1, -1).replace(/""/g, "\"");
  }
  return parseIdentifierOnly(trimmed, "option value");
}

function parseSolidityType(typeName: string): SolidityType {
  const source = typeName.trim();
  const normalized = source.toLowerCase();

  if (normalized === "address" || normalized === "bool" || normalized === "string" || normalized === "bytes") {
    return { source, solidity: normalized };
  }

  if (normalized === "boolean") {
    return { source, solidity: "bool" };
  }

  if (normalized === "text" || /^varchar\([0-9]+\)$/.test(normalized)) {
    return { source, solidity: "string" };
  }

  if (normalized === "uint") {
    return { source, solidity: "uint256" };
  }

  if (normalized === "int") {
    return { source, solidity: "int256" };
  }

  const uintMatch = /^uint([0-9]+)$/.exec(normalized);
  if (uintMatch && INTEGER_WIDTHS.has(uintMatch[1])) {
    return { source, solidity: normalized };
  }

  const intMatch = /^int([0-9]+)$/.exec(normalized);
  if (intMatch && INTEGER_WIDTHS.has(intMatch[1])) {
    return { source, solidity: normalized };
  }

  const bytesMatch = /^bytes([0-9]+)$/.exec(normalized);
  if (bytesMatch && BYTES_WIDTHS.has(bytesMatch[1])) {
    return { source, solidity: normalized };
  }

  throw new DdlError(`Unsupported column type "${source}". Use an EVM type like address, bool, uint256, int256, bytes32, bytes, or string.`);
}

function stripComments(input: string): string {
  let output = "";
  let index = 0;
  let quote: "'" | "\"" | null = null;

  while (index < input.length) {
    const current = input[index];
    const next = input[index + 1];

    if (quote) {
      output += current;
      if (current === quote) {
        if (input[index + 1] === quote) {
          output += input[index + 1];
          index += 2;
          continue;
        }
        quote = null;
      }
      index += 1;
      continue;
    }

    if (current === "'" || current === "\"") {
      quote = current;
      output += current;
      index += 1;
      continue;
    }

    if (current === "-" && next === "-") {
      index += 2;
      while (index < input.length && input[index] !== "\n") {
        index += 1;
      }
      output += "\n";
      continue;
    }

    if (current === "/" && next === "*") {
      index += 2;
      while (index < input.length && !(input[index] === "*" && input[index + 1] === "/")) {
        output += input[index] === "\n" ? "\n" : " ";
        index += 1;
      }
      if (index >= input.length) {
        throw new DdlError("Unterminated block comment.");
      }
      index += 2;
      continue;
    }

    output += current;
    index += 1;
  }

  if (quote) {
    throw new DdlError("Unterminated quoted string or identifier.");
  }

  return output;
}

function splitStatements(input: string): string[] {
  return splitTopLevel(input, ";")
    .map((statement) => statement.trim())
    .filter((statement) => statement.length > 0);
}

function splitTopLevel(input: string, delimiter: "," | ";" | "="): string[] {
  const parts: string[] = [];
  let start = 0;
  let depth = 0;
  let quote: "'" | "\"" | null = null;

  for (let index = 0; index < input.length; index += 1) {
    const current = input[index];

    if (quote) {
      if (current === quote) {
        if (input[index + 1] === quote) {
          index += 1;
        } else {
          quote = null;
        }
      }
      continue;
    }

    if (current === "'" || current === "\"") {
      quote = current;
      continue;
    }

    if (current === "(") {
      depth += 1;
      continue;
    }

    if (current === ")") {
      depth -= 1;
      if (depth < 0) {
        throw new DdlError("Unexpected closing parenthesis.");
      }
      continue;
    }

    if (depth === 0 && current === delimiter) {
      parts.push(input.slice(start, index));
      start = index + 1;
    }
  }

  if (quote) {
    throw new DdlError("Unterminated quoted string or identifier.");
  }
  if (depth !== 0) {
    throw new DdlError("Unbalanced parentheses.");
  }

  parts.push(input.slice(start));
  return parts;
}

function findFirstParen(input: string, offset: number): number {
  let quote: "'" | "\"" | null = null;

  for (let index = offset; index < input.length; index += 1) {
    const current = input[index];
    if (quote) {
      if (current === quote) {
        if (input[index + 1] === quote) {
          index += 1;
        } else {
          quote = null;
        }
      }
      continue;
    }
    if (current === "'" || current === "\"") {
      quote = current;
      continue;
    }
    if (current === "(") {
      return index;
    }
  }

  return -1;
}

function findMatchingParen(input: string, openIndex: number): number {
  let depth = 0;
  let quote: "'" | "\"" | null = null;

  for (let index = openIndex; index < input.length; index += 1) {
    const current = input[index];
    if (quote) {
      if (current === quote) {
        if (input[index + 1] === quote) {
          index += 1;
        } else {
          quote = null;
        }
      }
      continue;
    }
    if (current === "'" || current === "\"") {
      quote = current;
      continue;
    }
    if (current === "(") {
      depth += 1;
      continue;
    }
    if (current === ")") {
      depth -= 1;
      if (depth === 0) {
        return index;
      }
    }
  }

  throw new DdlError("Unbalanced parentheses in CREATE TABLE statement.");
}

function readIdentifier(input: string, label: string): IdentifierRead {
  if (input.startsWith("\"")) {
    let value = "";
    for (let index = 1; index < input.length; index += 1) {
      const current = input[index];
      if (current === "\"") {
        if (input[index + 1] === "\"") {
          value += "\"";
          index += 1;
          continue;
        }
        return {
          value,
          rest: input.slice(index + 1)
        };
      }
      value += current;
    }
    throw new DdlError(`Unterminated quoted ${label}.`);
  }

  const match = /^([A-Za-z_][A-Za-z0-9_]*)/.exec(input);
  if (!match) {
    throw new DdlError(`Invalid ${label}: ${preview(input)}.`);
  }

  return {
    value: match[1],
    rest: input.slice(match[1].length)
  };
}

function parseIdentifierOnly(input: string, label: string): string {
  const read = readIdentifier(input, label);
  if (read.rest.trim().length > 0) {
    throw new DdlError(`Invalid ${label}: ${preview(input)}.`);
  }
  return read.value;
}

function preview(value: string): string {
  const compact = value.replace(/\s+/g, " ").trim();
  return compact.length > 80 ? `${compact.slice(0, 77)}...` : compact;
}
