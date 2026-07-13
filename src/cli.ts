#!/usr/bin/env node

import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { spawnSync } from "node:child_process";

function main(argv: string[]): void {
  const root = resolve(__dirname, "..");
  const manifestPath = resolve(root, "crates", "solddl", "Cargo.toml");

  if (!existsSync(manifestPath)) {
    process.stderr.write(
      `Rust core not found at ${manifestPath}. Build or package the SolDDL Rust binary before running the CLI.\n`
    );
    process.exitCode = 1;
    return;
  }

  const result = spawnSync(
    "cargo",
    ["run", "--quiet", "--manifest-path", manifestPath, "--", ...argv.slice(2)],
    {
      cwd: root,
      stdio: "inherit"
    }
  );

  if (result.error) {
    process.stderr.write(`${result.error.message}\n`);
    process.exitCode = 1;
    return;
  }

  process.exitCode = result.status ?? 1;
}

main(process.argv);
