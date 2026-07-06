import { DdlError } from "./types";

const SOLIDITY_KEYWORDS = new Set([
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
  "while"
]);

export function toSolidityIdentifier(input: string, label: string): string {
  const identifier = toCamelCase(input, false);
  assertSolidityIdentifier(identifier, label);
  return identifier;
}

export function toSolidityTypeName(input: string, label: string): string {
  const identifier = toCamelCase(input, true);
  assertSolidityIdentifier(identifier, label);
  return identifier;
}

export function toConstantName(input: string, label: string): string {
  const words = wordsFrom(input);
  if (words.length === 0) {
    throw new DdlError(`Cannot derive Solidity constant name for ${label}.`);
  }
  const identifier = words.map((word) => word.toUpperCase()).join("_");
  assertSolidityIdentifier(identifier, label);
  return identifier;
}

export function assertSolidityIdentifier(identifier: string, label: string): void {
  if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(identifier)) {
    throw new DdlError(`Generated Solidity identifier for ${label} is invalid: "${identifier}".`);
  }
  if (SOLIDITY_KEYWORDS.has(identifier.toLowerCase())) {
    throw new DdlError(`Generated Solidity identifier for ${label} is reserved: "${identifier}".`);
  }
}

function toCamelCase(input: string, upperFirst: boolean): string {
  const words = wordsFrom(input);
  if (words.length === 0) {
    throw new DdlError(`Cannot derive Solidity identifier from "${input}".`);
  }

  return words
    .map((word, index) => {
      const lower = word.toLowerCase();
      if (index === 0 && !upperFirst) {
        return lower;
      }
      return `${lower[0].toUpperCase()}${lower.slice(1)}`;
    })
    .join("");
}

function wordsFrom(input: string): string[] {
  return input
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .split(/[^A-Za-z0-9]+/)
    .map((part) => part.trim())
    .filter(Boolean);
}
