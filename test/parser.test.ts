import { describe, expect, it } from "vitest";
import { parseSchema } from "../src/parser";

describe("parseSchema", () => {
  it("parses inline and table-level primary keys", () => {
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
      ) WITH (slot = 'token.allowances');
    `);

    expect(schema.tables).toHaveLength(2);
    expect(schema.tables[0]).toMatchObject({
      name: "balances",
      primaryKey: ["account"]
    });
    expect(schema.tables[1]).toMatchObject({
      name: "allowances",
      primaryKey: ["owner", "spender"],
      options: { slot: "token.allowances" }
    });
  });

  it("parses singleton records without a primary key", () => {
    const schema = parseSchema(`
      CREATE TABLE metadata (
        name text NOT NULL,
        decimals uint8 NOT NULL,
        paused boolean NOT NULL
      );
    `);

    expect(schema.tables[0]?.columns.map((column) => column.type.solidity)).toEqual([
      "string",
      "uint8",
      "bool"
    ]);
    expect(schema.tables[0]?.primaryKey).toEqual([]);
  });

  it("rejects unsupported column constraints", () => {
    expect(() =>
      parseSchema(`
        CREATE TABLE balances (
          account address PRIMARY KEY,
          amount uint256 DEFAULT 0
        );
      `)
    ).toThrow(/Unsupported column constraint/);
  });

  it("rejects primary keys that reference unknown columns", () => {
    expect(() =>
      parseSchema(`
        CREATE TABLE balances (
          account address,
          amount uint256,
          PRIMARY KEY (owner)
        );
      `)
    ).toThrow(/unknown column/);
  });
});
