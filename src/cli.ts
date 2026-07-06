#!/usr/bin/env node

import { readFile, writeFile } from "node:fs/promises";
import { stdin, stdout, stderr } from "node:process";
import { generateSolidity } from "./generator";
import { parseSchema } from "./parser";
import { DdlError } from "./types";

interface CliOptions {
  input?: string;
  out?: string;
  libraryName?: string;
  namespace?: string;
  pragma?: string;
  license?: string;
  help: boolean;
}

async function main(argv: string[]): Promise<void> {
  const command = argv[2];
  if (!command || command === "--help" || command === "-h") {
    printHelp();
    return;
  }

  if (command !== "generate") {
    throw new DdlError(`Unknown command "${command}".`);
  }

  const options = parseArgs(argv.slice(3));
  if (options.help) {
    printHelp();
    return;
  }

  if (!options.input) {
    throw new DdlError("Missing input file. Use '-' to read DDL from stdin.");
  }

  const ddl = options.input === "-" ? await readStdin() : await readFile(options.input, "utf8");
  const schema = parseSchema(ddl);
  const solidity = generateSolidity(schema, {
    libraryName: options.libraryName,
    namespace: options.namespace,
    pragma: options.pragma,
    license: options.license
  });

  if (options.out) {
    await writeFile(options.out, solidity, "utf8");
    return;
  }

  stdout.write(solidity);
}

function parseArgs(args: string[]): CliOptions {
  const options: CliOptions = { help: false };

  for (let index = 0; index < args.length; index += 1) {
    const arg = args[index];
    switch (arg) {
      case "--help":
      case "-h":
        options.help = true;
        break;
      case "--out":
      case "--output":
      case "-o":
        options.out = readValue(args, ++index, arg);
        break;
      case "--library":
      case "--contract":
        options.libraryName = readValue(args, ++index, arg);
        break;
      case "--namespace":
      case "--slot-namespace":
        options.namespace = readValue(args, ++index, arg);
        break;
      case "--pragma":
        options.pragma = readValue(args, ++index, arg);
        break;
      case "--license":
        options.license = readValue(args, ++index, arg);
        break;
      default:
        if (arg.startsWith("-")) {
          throw new DdlError(`Unknown option "${arg}".`);
        }
        if (options.input) {
          throw new DdlError(`Unexpected extra argument "${arg}".`);
        }
        options.input = arg;
    }
  }

  return options;
}

function readValue(args: string[], index: number, option: string): string {
  const value = args[index];
  if (!value || value.startsWith("-")) {
    throw new DdlError(`Option ${option} requires a value.`);
  }
  return value;
}

function readStdin(): Promise<string> {
  return new Promise((resolve, reject) => {
    let data = "";
    stdin.setEncoding("utf8");
    stdin.on("data", (chunk) => {
      data += chunk;
    });
    stdin.on("end", () => resolve(data));
    stdin.on("error", reject);
  });
}

function printHelp(): void {
  stdout.write(`evm-storage-ddl

Generate Solidity storage libraries from a small SQL/DDL subset.

Usage:
  evm-storage-ddl generate <schema.sql> [options]
  evm-storage-ddl generate - --library AppStorage --namespace app.v1

Options:
  -o, --out <path>             Write Solidity output to a file.
      --library <name>         Solidity library name. Default: GeneratedStorage.
      --contract <name>        Alias for --library.
      --namespace <value>      Slot namespace prefix. Default: evm.storage.
      --slot-namespace <value> Alias for --namespace.
      --pragma <value>         Solidity pragma. Default: ^0.8.24.
      --license <value>        SPDX license value. Default: MIT.
  -h, --help                   Show this help.
`);
}

main(process.argv).catch((error: unknown) => {
  if (error instanceof DdlError) {
    stderr.write(`${error.message}\n`);
    process.exitCode = 1;
    return;
  }

  if (error instanceof Error) {
    stderr.write(`${error.stack ?? error.message}\n`);
  } else {
    stderr.write(`${String(error)}\n`);
  }
  process.exitCode = 1;
});
