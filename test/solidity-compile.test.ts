import { describe, expect, it } from "vitest";
import solc from "solc";
import { generateSolidity } from "../src/generator";
import { parseSchema } from "../src/parser";

interface SolcOutput {
  errors?: Array<{
    severity: "error" | "warning" | "info";
    formattedMessage: string;
  }>;
}

describe("generated Solidity", () => {
  it("compiles with solc", () => {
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

      CREATE TABLE minters (
        account address PRIMARY KEY
      );
    `);

    const generatedLibrary = generateSolidity(schema, {
      libraryName: "TokenStorage",
      namespace: "example.token.v1"
    });
    const source = `${generatedLibrary}
contract TokenStorageConsumer {
    function setBalance(address account, uint256 amount) external {
        TokenStorage.balances(account).amount = amount;
    }

    function setAllowance(address owner, address spender, uint256 amount) external {
        TokenStorage.allowances(owner, spender).amount = amount;
    }

    function setMetadata(string calldata name, string calldata symbol, uint8 decimals) external {
        TokenStorage.metadata().name = name;
        TokenStorage.metadata().symbol = symbol;
        TokenStorage.metadata().decimals = decimals;
    }

    function addMinter(address account) external {
        TokenStorage.minters(account).exists = true;
    }
}
`;

    const output = JSON.parse(
      solc.compile(
        JSON.stringify({
          language: "Solidity",
          sources: {
            "TokenStorage.sol": {
              content: source
            }
          },
          settings: {
            outputSelection: {
              "*": {
                "*": ["abi"]
              }
            }
          }
        })
      )
    ) as SolcOutput;

    const errors = output.errors?.filter((error) => error.severity === "error") ?? [];
    expect(errors.map((error) => error.formattedMessage)).toEqual([]);
  });
});
