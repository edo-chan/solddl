# SolDDL v0

This document defines the first serious shape of SolDDL: a SQL-like DDL for
declaring Solidity storage layouts. The DSL borrows SQL syntax for declarations,
but it is not a general SQL implementation and does not model a relational
database.

Status: this is an experimental v0 prototype. It is intended for design review
and generated Solidity experiments, not production deployment without manifest
compatibility checks and packaging hardening.

## Goal

Generate Solidity storage libraries from a small, explicit schema language:

- one storage namespace per schema
- singleton structs for tables without primary keys
- mapping-backed tables for keyed records
- explicit nullability and existence storage
- ERC-7201-style namespaced storage support
- storage reference accessors only

The generated code should stop at the storage boundary. Authorization,
validation, lifecycle transitions, events, token transfers, and other business
logic belong in the consuming contract.

## Non-Goals

The v0 DSL does not generate:

- CRUD methods
- getters that return domain-specific data
- setters or update helpers
- events
- authorization checks
- enumerable indexes
- migration scripts
- packed-storage optimization
- Solidity business logic

These can be added later behind explicit schema features.

## Syntax

### Schema

```sql
CREATE SCHEMA swig_storage
WITH (
  namespace = 'swig.wallet.v1',
  storage_layout = 'erc7201'
);
```

The schema name is the codegen-facing name. For example, `swig_storage` can
become `SwigStorageLayout` and `SwigStorage`.

The `namespace` option is the storage identity. Once deployed, it must be
treated as stable persistent state.

The `storage_layout` option selects the storage-root derivation strategy. The
first supported value is `erc7201`.

A namespace suffix like `v1` is part of the persistent storage identity, not a
normal software version. Do not bump it for ordinary code upgrades. Change the
namespace only when intentionally creating a separate empty storage namespace or
when writing an explicit migration between namespaces.

For `storage_layout = 'erc7201'`, the root slot must be derived using the
[ERC-7201](https://eips.ethereum.org/EIPS/eip-7201) formula:

```solidity
keccak256(abi.encode(uint256(keccak256(bytes(namespace))) - 1)) &
    ~bytes32(uint256(0xff))
```

Codegen should precompute this value and emit a literal `bytes32` constant.
It must not use plain `keccak256(namespace)` as the root. The generated layout
struct should include the corresponding NatSpec annotation:

```solidity
/// @custom:storage-location erc7201:swig.wallet.v1
```

### Tables

```sql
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

A table without a primary key is a singleton struct under the schema layout.
A table with a primary key is a mapping-backed table. Compound primary keys
become nested mappings in key order.

Under schema-level `storage_layout = 'erc7201'`, table-level storage-slot
overrides are not supported in v0. Every table is a field under the schema root
layout. Per-table independent roots can be considered later as a separate
storage model.

## Storage Semantics

### Schema Namespace

All tables in a schema live under the same storage namespace by default. This is
the right default for one product or module that should evolve as one storage
layout.

Use a separate schema namespace only when state has a separate upgrade,
ownership, security, or plugin boundary.

### Tables

Tables are storage declarations, not database tables.

```sql
CREATE TABLE roles (
  swig_id uint256,
  role_id uint32,
  exists bool NOT NULL,
  authority address NOT NULL,
  PRIMARY KEY (swig_id, role_id)
);
```

lowers to a Solidity shape like:

```solidity
struct RolesRow {
    bool exists;
    address authority;
}

struct RolesTable {
    mapping(uint256 => mapping(uint32 => RolesRow)) rows;
}
```

Primary-key columns are used to address storage and are not duplicated inside
the row struct.

### Singleton Tables

Tables without primary keys become singleton records:

```sql
CREATE TABLE counters (
  next_swig_id uint256 NOT NULL
);
```

lowers to:

```solidity
struct Counters {
    uint256 nextSwigId;
}
```

### Existence

EVM storage defaults to zero values. A row that has never been written can look
the same as a row whose fields are all zero.

For v0, existence is explicit schema state:

```sql
exists bool NOT NULL
```

For keyed tables, `exists` is reserved for this row-existence field and must be
the first non-primary-key column, declared exactly as `exists bool NOT NULL`.
The generator validates the spelling, type, nullability, and position. The field
is emitted as ordinary storage, but the name is reserved so schema readers and
compatibility checks can treat it consistently. Singleton tables cannot declare
a column named `exists` in v0.

The generator does not automatically set or clear `exists`. Consuming contract
logic owns that behavior.

### Nullability

Every non-primary-key column must explicitly say `NULL` or `NOT NULL`.

Primary-key columns are implicitly not nullable.

Nullable fields generate a presence bit immediately before the value:

```sql
label string NULL
```

lowers to:

```solidity
bool labelIsSet;
string label;
```

The consuming contract owns setting and clearing both fields:

```solidity
role.labelIsSet = true;
role.label = label;

role.labelIsSet = false;
delete role.label;
```

### Primary Keys

Single-column primary keys become direct mappings:

```solidity
mapping(uint256 => SwigsRow) rows;
```

Compound primary keys become nested mappings:

```solidity
mapping(uint256 => mapping(uint32 => RolesRow)) rows;
```

Hash-based composite keys can be considered later, but nested mappings are the
v0 default because they are explicit and Solidity-native.

### Types

The v0 type set is the Solidity/EVM primitive set already used by the package:

- `address`
- `bool`
- `uint`, `uint8` through `uint256`
- `int`, `int8` through `int256`
- `bytes`, `bytes1` through `bytes32`
- `string`

SQL-like aliases may be accepted during parsing:

- `boolean` maps to `bool`
- `text` maps to `string`
- `varchar(n)` maps to `string`

Primary-key types are intentionally narrower than Solidity's full mapping-key
set in v0. They must be fixed-size scalar keys:

- `address`
- `bool`
- `uint`, `uint8` through `uint256`
- `int`, `int8` through `int256`
- `bytes1` through `bytes32`

Dynamic types such as `string` and `bytes` are excluded from primary keys in v0,
even though Solidity accepts them as mapping keys, because their key encoding and
gas profile are less predictable. Nullable fields cannot be primary keys.

## Generated Solidity Shape

Given:

```sql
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
```

generate a library shaped like:

```solidity
library SwigStorage {
    /// @custom:storage-location erc7201:swig.wallet.v1
    struct SwigStorageLayout {
        SwigsTable swigs;
        RolesTable roles;
    }

    struct SwigsRow {
        bool exists;
        address createdBy;
        uint64 createdAt;
        uint32 nextRoleId;
    }

    struct SwigsTable {
        mapping(uint256 => SwigsRow) rows;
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

    bytes32 internal constant SWIG_STORAGE_LOCATION = 0x...;

    function layout() internal pure returns (SwigStorageLayout storage $) {
        assembly {
            $.slot := SWIG_STORAGE_LOCATION
        }
    }

    function swigRef(uint256 swigId)
        internal
        view
        returns (SwigsRow storage row)
    {
        row = layout().swigs.rows[swigId];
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

The generator emits storage references. It does not emit business operations.

## Usage Example

Adding a role remains consuming-contract logic:

```solidity
SwigStorage.SwigsRow storage swig = SwigStorage.swigRef(swigId);
require(swig.exists, "missing swig");

uint32 roleId = swig.nextRoleId;
swig.nextRoleId = roleId + 1;

SwigStorage.RolesRow storage role = SwigStorage.roleRef(swigId, roleId);
role.exists = true;
role.authority = authority;
role.createdAt = uint64(block.timestamp);
```

## Parser and Lowering

Use Rust `sqlparser` for syntax parsing, then lower its broad SQL AST into a
narrow EVM storage AST.

The Rust core should be the source of truth for parsing, lowering, validation,
manifest generation, and Solidity generation. The npm package can remain as a
thin CLI/distribution wrapper during migration, either by invoking a bundled
native binary or calling a WASM build. Avoid maintaining separate TS and Rust
semantic implementations.

The parser should accept SQL-like syntax. The lowering pass should enforce the
DSL boundary:

- reject non-DDL statements
- reject unsupported DDL statements
- reject unsupported constraints
- reject table-level `WITH` options under schema-root `erc7201` layout
- reject unsupported data types
- reject nullable primary keys
- reject dynamic primary-key types
- require explicit nullability for non-primary-key columns
- require exactly one schema declaration per input file
- require table names and generated Solidity identifiers to be unique
- reject generated field-name collisions, including nullable `<field>IsSet`
  fields

## Compatibility Checks

Storage layout changes are compatibility-sensitive. A later version should emit
a manifest and compare old/new manifests before generation.

Likely unsafe changes:

- changing `namespace`
- changing `storage_layout`
- renaming a table
- renaming a column
- changing table declaration order under a schema-root layout
- reordering fields in a row
- changing a column type
- changing primary-key columns or order
- changing nullability
- removing a field

Likely safe changes:

- appending a new table after all existing tables, if prior root-field order is preserved
- appending a new non-primary-key field to the end of a row when layout rules permit it
- appending a nullable field and its presence bit to the end of a row when layout rules permit it

The exact compatibility matrix should be implemented before this tool is used
for deployed upgradeable storage.

## Open Questions

- Should enum-like values be represented as integer columns only in v0, or should
  the DSL support named enums?
- Should generated row-ref functions use singular names like `roleRef` or table
  names like `rolesRef`?
- Should schema names produce the Solidity library name by default, or should
  library name remain a separate CLI option?
