import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { describe, expect, it } from "vitest";
import solc from "solc";

const root = resolve(__dirname, "..");
const manifestPath = resolve(root, "crates", "solddl", "Cargo.toml");

function runCore(args: string[], input?: string) {
  return spawnSync("cargo", ["run", "--quiet", "--manifest-path", manifestPath, "--", ...args], {
    cwd: root,
    input,
    encoding: "utf8"
  });
}

const swigSchema = `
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

CREATE TABLE role_actions (
  swig_id uint256,
  role_id uint32,
  action_id uint32,
  exists bool NOT NULL,
  action_type uint16 NOT NULL,
  payload bytes NOT NULL,
  PRIMARY KEY (swig_id, role_id, action_id)
);
`;

interface SolcOutput {
  errors?: Array<{
    severity: "error" | "warning" | "info";
    formattedMessage: string;
  }>;
}

describe("Rust CLI", () => {
  it("emits a normalized manifest", () => {
    const result = runCore(["manifest", "-"], swigSchema);

    expect(result.status).toBe(0);
    const manifest = JSON.parse(result.stdout) as {
      name: string;
      namespace: string;
      tables: Array<{ name: string; primary_key: string[] }>;
    };
    expect(manifest.name).toBe("swig_storage");
    expect(manifest.namespace).toBe("swig.wallet.v1");
    expect(manifest.tables.find((table) => table.name === "roles")?.primary_key).toEqual([
      "swig_id",
      "role_id"
    ]);
  });

  it("rejects missing nullability and table-level slot overrides", () => {
    const missingNullability = runCore(
      ["manifest", "-"],
      `
      CREATE SCHEMA s WITH (namespace = 's', storage_layout = 'erc7201');
      CREATE TABLE t (
        id uint256 PRIMARY KEY,
        exists bool NOT NULL,
        value uint256
      );
      `
    );
    expect(missingNullability.status).toBe(1);
    expect(missingNullability.stderr).toContain("must explicitly say NULL or NOT NULL");

    const slotOverride = runCore(
      ["manifest", "-"],
      `
      CREATE SCHEMA s WITH (namespace = 's', storage_layout = 'erc7201');
      CREATE TABLE t (
        id uint256 PRIMARY KEY,
        exists bool NOT NULL
      ) WITH (slot = 's.t');
      `
    );
    expect(slotOverride.status).toBe(1);
    expect(slotOverride.stderr).toContain("table-level WITH/options");
  });

  it("generates Solidity that compiles", () => {
    const result = runCore(["generate", "-", "--library", "SwigStorage"], swigSchema);
    expect(result.status).toBe(0);
    expect(result.stdout).toContain("/// @custom:storage-location erc7201:swig.wallet.v1");
    expect(result.stdout).toContain("bool labelIsSet;");
    expect(result.stdout).toContain("function roleRef(uint256 swigId, uint32 roleId)");
    expect(result.stdout).toContain(
      "function roleActionRef(uint256 swigId, uint32 roleId, uint32 actionId)"
    );

    const source = `${result.stdout}
contract SwigStorageConsumer {
    function createSwig(uint256 swigId) external {
        SwigStorage.SwigsRow storage swig = SwigStorage.swigRef(swigId);
        swig.exists = true;
        swig.createdBy = msg.sender;
        swig.createdAt = uint64(block.timestamp);
        swig.nextRoleId = 1;
    }

    function addRole(uint256 swigId, uint32 roleId, address authority, string calldata label) external {
        SwigStorage.RolesRow storage role = SwigStorage.roleRef(swigId, roleId);
        role.exists = true;
        role.authority = authority;
        role.labelIsSet = true;
        role.label = label;
        role.createdAt = uint64(block.timestamp);
    }

    function addRoleAction(uint256 swigId, uint32 roleId, uint32 actionId, uint16 actionType, bytes calldata payload) external {
        SwigStorage.RoleActionsRow storage action = SwigStorage.roleActionRef(swigId, roleId, actionId);
        action.exists = true;
        action.actionType = actionType;
        action.payload = payload;
    }
}
`;

    const output = JSON.parse(
      solc.compile(
        JSON.stringify({
          language: "Solidity",
          sources: {
            "SwigStorage.sol": {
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

  it("writes generated output to a file", () => {
    const dir = mkdtempSync(join(tmpdir(), "solddl-"));
    const input = join(dir, "schema.sql");
    const output = join(dir, "SwigStorage.sol");
    writeFileSync(input, swigSchema, "utf8");

    const result = runCore(["generate", input, "--library", "SwigStorage", "--out", output]);

    expect(result.status).toBe(0);
    expect(result.stderr).toBe("");
    expect(readFileSync(output, "utf8")).toContain("library SwigStorage");
  });
});
