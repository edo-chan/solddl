# evm-storage-ddl

`evm-storage-ddl` generates Solidity storage libraries from a small SQL/DDL subset.

The initial target is contract code that wants relational-looking storage declarations while still emitting explicit EVM storage primitives: named storage slots, structs, mappings, and typed accessors.

## Example

```sql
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
```

Generate Solidity:

```bash
npm run build
node dist/cli.js generate examples/token-storage.sql \
  --library TokenStorage \
  --namespace example.token.v1 \
  --out examples/TokenStorage.sol
```

The generated library uses one storage slot per table:

```solidity
library TokenStorage {
    bytes32 internal constant BALANCES_SLOT = keccak256("example.token.v1.balances");

    struct BalancesRow {
        uint256 amount;
    }

    struct BalancesTable {
        mapping(address => BalancesRow) rows;
    }

    function balances(address account) internal view returns (BalancesRow storage row) {
        row = balancesTable().rows[account];
    }
}
```

## DDL subset

Supported statements:

```sql
CREATE TABLE table_name (
  column_name evm_type [PRIMARY KEY] [NOT NULL],
  PRIMARY KEY (column_name, ...)
) WITH (slot = 'optional.explicit.slot');
```

Supported column types:

- Solidity/EVM primitives: `address`, `bool`, `uint`, `uint8` through `uint256`, `int`, `int8` through `int256`, `bytes`, `bytes1` through `bytes32`, `string`.
- SQL-like aliases: `boolean` to `bool`, `text` and `varchar(n)` to `string`.

Primary-key behavior:

- A table with one primary key generates `mapping(key => Row)`.
- A table with a compound primary key generates nested mappings in key order.
- A table without a primary key generates a singleton storage record.
- A table with only primary-key columns generates a `bool exists` sentinel field.

## Development

```bash
npm install
npm run check
npm run generate:example
```

## Current boundaries

This is intentionally narrow. It does not yet generate CRUD helpers, events, Solidity tests, migration compatibility checks, or packed-storage optimizations. Those should be added behind explicit DDL features instead of inferred from broad SQL behavior.
