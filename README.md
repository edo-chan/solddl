# SolDDL

SolDDL generates Solidity storage libraries from a small SQL-like DDL for EVM
storage layouts.

The v0 target is deliberately narrow: declare a schema-level ERC-7201 storage
namespace, define singleton or mapping-backed tables, and generate storage
reference accessors. Business logic stays in the consuming contract.

## Status

This is an experimental prototype. It is useful for design review and generated
Solidity experiments, but it is not production-safe for deployed upgradeable
storage until manifest compatibility checks and release packaging are hardened.

See [docs/solddl-v0.md](docs/solddl-v0.md) for the design rationale,
storage semantics, compatibility rules, and open questions.

## Example

```sql
CREATE SCHEMA swig_storage
WITH (
  namespace = 'swig.wallet.v1',
  storage_layout = 'erc7201'
);

CREATE TABLE counters (
  next_swig_id uint256 NOT NULL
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
```

Generate Solidity:

```bash
npm run build
node dist/cli.js generate examples/swig-storage.sql --out examples/SwigStorage.sol
```

The repository includes [examples/SwigStorage.sol](examples/SwigStorage.sol) as
a checked-in sample of the generated output.

Inspect the normalized manifest:

```bash
node dist/cli.js manifest examples/swig-storage.sql
```

The generated library is shaped like:

```solidity
library SwigStorage {
    /// @custom:storage-location erc7201:swig.wallet.v1
    struct SwigStorageLayout {
        Counters counters;
        SwigsTable swigs;
        RolesTable roles;
    }

    struct RolesRow {
        bool exists;
        address authority;
        bool labelIsSet;
        string label;
        uint64 createdAt;
    }

    struct RolesTable {
        mapping(uint256 => mapping(uint32 => RolesRow)) rows;
    }

    function roleRef(uint256 swigId, uint32 roleId)
        internal
        view
        returns (RolesRow storage row)
    {
        row = layout().roles.rows[swigId][roleId];
    }
}
```

## DDL Subset

Supported statements:

```sql
CREATE SCHEMA schema_name
WITH (
  namespace = 'stable.storage.namespace',
  storage_layout = 'erc7201'
);

CREATE TABLE table_name (
  key_column evm_type PRIMARY KEY,
  exists bool NOT NULL,
  value_column evm_type NULL,
  other_column evm_type NOT NULL
);

CREATE TABLE compound_key_table (
  key_a evm_type,
  key_b evm_type,
  exists bool NOT NULL,
  value_column evm_type NOT NULL,
  PRIMARY KEY (key_a, key_b)
);
```

Rules:

- Exactly one `CREATE SCHEMA` is required.
- `storage_layout` must be `erc7201`.
- Table-level `WITH (...)` options are rejected in v0.
- Every non-primary-key column must explicitly say `NULL` or `NOT NULL`.
- Primary-key columns are implicitly not nullable.
- Keyed tables must declare `exists bool NOT NULL` as the first non-primary-key column.
- Nullable columns generate a `<field>IsSet` presence field immediately before the value.
- Primary keys are restricted to fixed-size scalar Solidity types in v0.

Supported column types:

- `address`
- `bool`
- `uint`, `uint8` through `uint256`
- `int`, `int8` through `int256`
- `bytes`, `bytes1` through `bytes32`
- `string`
- aliases: `boolean`, `text`, `varchar(n)`

## Architecture

The compiler core is Rust:

- `sqlparser` parses SQL-like syntax.
- A lowering pass rejects everything outside the v0 storage DSL.
- The normalized schema can be emitted as a JSON manifest.
- Solidity generation emits one ERC-7201 schema root and storage reference accessors.

The npm CLI is a thin wrapper around the Rust core for this checkout.

## Development

```bash
npm install
npm run check
npm run generate:example
```

`npm run check` runs:

- TypeScript build for the npm wrapper
- Vitest CLI/`solc` integration tests
- Rust unit tests

## License

MIT
