import { DdlError, Schema, TableDefinition } from "./types";
import {
  assertSolidityIdentifier,
  toConstantName,
  toSolidityIdentifier,
  toSolidityTypeName
} from "./naming";

export interface GenerateSolidityOptions {
  libraryName?: string;
  namespace?: string;
  pragma?: string;
  license?: string;
}

interface TableNames {
  table: string;
  row: string;
  tableStruct: string;
  slotConstant: string;
  tableAccessor: string;
  rowAccessor: string;
}

export function generateSolidity(schema: Schema, options: GenerateSolidityOptions = {}): string {
  const libraryName = options.libraryName ?? "GeneratedStorage";
  const namespace = options.namespace ?? "evm.storage";
  const pragma = options.pragma ?? "^0.8.24";
  const license = options.license ?? "MIT";

  assertSolidityIdentifier(libraryName, "library name");
  validateSchema(schema);

  const lines: string[] = [
    `// SPDX-License-Identifier: ${license}`,
    `pragma solidity ${pragma};`,
    "",
    `library ${libraryName} {`
  ];

  for (const table of schema.tables) {
    const names = namesFor(table);
    const slot = table.options.slot ?? `${namespace}.${table.name}`;
    lines.push(`    bytes32 internal constant ${names.slotConstant} = keccak256("${escapeSolidityString(slot)}");`);
  }

  for (const table of schema.tables) {
    lines.push("");
    lines.push(...generateTable(table));
  }

  lines.push("}");
  lines.push("");

  return lines.join("\n");
}

function generateTable(table: TableDefinition): string[] {
  if (table.primaryKey.length === 0) {
    return generateSingleton(table);
  }

  return generateKeyedTable(table);
}

function generateSingleton(table: TableDefinition): string[] {
  const names = namesFor(table);
  const lines = [
    `    struct ${names.row} {`,
    ...table.columns.map((column) => `        ${column.type.solidity} ${toSolidityIdentifier(column.name, `${table.name}.${column.name}`)};`),
    "    }",
    "",
    `    function ${names.rowAccessor}() internal pure returns (${names.row} storage $) {`,
    `        bytes32 slot = ${names.slotConstant};`,
    "        assembly {",
    "            $.slot := slot",
    "        }",
    "    }"
  ];

  return lines;
}

function generateKeyedTable(table: TableDefinition): string[] {
  const names = namesFor(table);
  const primaryKeyColumns = primaryKeyColumnsFor(table);
  const rowColumns = table.columns.filter(
    (column) => !table.primaryKey.some((primaryKey) => sameIdentifier(primaryKey, column.name))
  );
  const rowFields =
    rowColumns.length > 0
      ? rowColumns.map((column) => `        ${column.type.solidity} ${toSolidityIdentifier(column.name, `${table.name}.${column.name}`)};`)
      : ["        bool exists;"];

  const lines = [
    `    struct ${names.row} {`,
    ...rowFields,
    "    }",
    "",
    `    struct ${names.tableStruct} {`,
    `        ${mappingType(primaryKeyColumns.map((column) => column.type.solidity), names.row)} rows;`,
    "    }",
    "",
    `    function ${names.tableAccessor}() internal pure returns (${names.tableStruct} storage $) {`,
    `        bytes32 slot = ${names.slotConstant};`,
    "        assembly {",
    "            $.slot := slot",
    "        }",
    "    }",
    "",
    `    function ${names.rowAccessor}(${primaryKeyColumns.map((column) => `${column.type.solidity} ${toSolidityIdentifier(column.name, `${table.name}.${column.name}`)}`).join(", ")}) internal view returns (${names.row} storage row) {`,
    `        row = ${names.tableAccessor}().rows${primaryKeyColumns.map((column) => `[${toSolidityIdentifier(column.name, `${table.name}.${column.name}`)}]`).join("")};`,
    "    }"
  ];

  return lines;
}

function mappingType(keys: string[], valueType: string): string {
  if (keys.length === 0) {
    return valueType;
  }

  const [first, ...rest] = keys;
  return `mapping(${first} => ${mappingType(rest, valueType)})`;
}

function validateSchema(schema: Schema): void {
  if (schema.tables.length === 0) {
    throw new DdlError("Schema must contain at least one table.");
  }

  const accessors = new Set<string>();
  const structs = new Set<string>();
  const constants = new Set<string>();

  for (const table of schema.tables) {
    const names = namesFor(table);
    trackUnique(structs, names.row, `struct ${names.row}`);
    if (table.primaryKey.length > 0) {
      trackUnique(structs, names.tableStruct, `struct ${names.tableStruct}`);
      trackUnique(accessors, names.tableAccessor, `function ${names.tableAccessor}`);
    }
    trackUnique(accessors, names.rowAccessor, `function ${names.rowAccessor}`);
    trackUnique(constants, names.slotConstant, `constant ${names.slotConstant}`);
    primaryKeyColumnsFor(table);
  }
}

function primaryKeyColumnsFor(table: TableDefinition) {
  return table.primaryKey.map((primaryKey) => {
    const column = table.columns.find((candidate) => sameIdentifier(candidate.name, primaryKey));
    if (!column) {
      throw new DdlError(`PRIMARY KEY in table "${table.name}" references unknown column "${primaryKey}".`);
    }
    return column;
  });
}

function trackUnique(values: Set<string>, value: string, label: string): void {
  if (values.has(value)) {
    throw new DdlError(`Generated Solidity ${label} conflicts with another generated identifier.`);
  }
  values.add(value);
}

function namesFor(table: TableDefinition): TableNames {
  const tableType = toSolidityTypeName(table.name, `table ${table.name}`);
  const tableIdentifier = toSolidityIdentifier(table.name, `table ${table.name}`);
  return {
    table: tableIdentifier,
    row: table.primaryKey.length > 0 ? `${tableType}Row` : tableType,
    tableStruct: `${tableType}Table`,
    slotConstant: `${toConstantName(table.name, `table ${table.name}`)}_SLOT`,
    tableAccessor: `${tableIdentifier}Table`,
    rowAccessor: tableIdentifier
  };
}

function sameIdentifier(left: string, right: string): boolean {
  return left.toLowerCase() === right.toLowerCase();
}

function escapeSolidityString(input: string): string {
  return input.replace(/\\/g, "\\\\").replace(/"/g, "\\\"");
}
