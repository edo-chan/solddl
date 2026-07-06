import { describe, expect, it } from "vitest";
import { generateSolidity } from "../src/generator";
import { parseSchema } from "../src/parser";

describe("generateSolidity", () => {
  it("generates per-table storage slots and accessors", () => {
    const schema = parseSchema(`
      CREATE TABLE balances (
        account address PRIMARY KEY,
        amount uint256 NOT NULL
      );

      CREATE TABLE allowances (
        owner address,
        spender address,
        amount uint256 NOT NULL,
        PRIMARY KEY (owner, spender)
      );

      CREATE TABLE metadata (
        name string NOT NULL,
        symbol string NOT NULL,
        decimals uint8 NOT NULL
      );
    `);

    expect(
      generateSolidity(schema, {
        libraryName: "TokenStorage",
        namespace: "example.token.v1"
      })
    ).toContain(`library TokenStorage {
    bytes32 internal constant BALANCES_SLOT = keccak256("example.token.v1.balances");
    bytes32 internal constant ALLOWANCES_SLOT = keccak256("example.token.v1.allowances");
    bytes32 internal constant METADATA_SLOT = keccak256("example.token.v1.metadata");

    struct BalancesRow {
        uint256 amount;
    }

    struct BalancesTable {
        mapping(address => BalancesRow) rows;
    }

    function balancesTable() internal pure returns (BalancesTable storage $) {
        bytes32 slot = BALANCES_SLOT;
        assembly {
            $.slot := slot
        }
    }

    function balances(address account) internal view returns (BalancesRow storage row) {
        row = balancesTable().rows[account];
    }

    struct AllowancesRow {
        uint256 amount;
    }

    struct AllowancesTable {
        mapping(address => mapping(address => AllowancesRow)) rows;
    }`);
  });

  it("adds an existence sentinel for key-only tables", () => {
    const schema = parseSchema(`
      CREATE TABLE minters (
        account address PRIMARY KEY
      );
    `);

    expect(generateSolidity(schema)).toContain(`struct MintersRow {
        bool exists;
    }`);
  });

  it("rejects generated Solidity keyword collisions", () => {
    const schema = parseSchema(`
      CREATE TABLE contract (
        account address PRIMARY KEY
      );
    `);

    expect(() => generateSolidity(schema)).toThrow(/reserved/);
  });
});
