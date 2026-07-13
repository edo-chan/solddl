use std::fs;
use std::io::{self, Read, Write};
use std::process::ExitCode;

use solddl::{generate_solidity, manifest_json, parse_schema, GenerateOptions};

#[derive(Debug, Default)]
struct CliOptions {
    input: Option<String>,
    out: Option<String>,
    library_name: Option<String>,
    pragma: Option<String>,
    license: Option<String>,
    help: bool,
}

fn main() -> ExitCode {
    match run(std::env::args().collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "{error}");
            ExitCode::from(1)
        }
    }
}

fn run(argv: Vec<String>) -> Result<(), String> {
    let Some(command) = argv.get(1).map(String::as_str) else {
        print_help();
        return Ok(());
    };
    if command == "--help" || command == "-h" {
        print_help();
        return Ok(());
    }

    let options = parse_args(&argv[2..])?;
    if options.help {
        print_help();
        return Ok(());
    }
    let input = options
        .input
        .as_deref()
        .ok_or_else(|| "missing input file; use '-' to read DDL from stdin".to_owned())?;
    let ddl = read_input(input)?;
    let schema = parse_schema(&ddl).map_err(|error| error.to_string())?;

    let output = match command {
        "generate" => generate_solidity(
            &schema,
            &GenerateOptions {
                library_name: options.library_name,
                pragma: options.pragma,
                license: options.license,
            },
        )
        .map_err(|error| error.to_string())?,
        "manifest" => manifest_json(&schema).map_err(|error| error.to_string())? + "\n",
        other => return Err(format!("unknown command \"{other}\"")),
    };

    if let Some(out) = options.out {
        fs::write(out, output).map_err(|error| error.to_string())?;
    } else {
        print!("{output}");
    }
    Ok(())
}

fn parse_args(args: &[String]) -> Result<CliOptions, String> {
    let mut options = CliOptions::default();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--help" | "-h" => options.help = true,
            "--out" | "--output" | "-o" => {
                index += 1;
                options.out = Some(read_value(args, index, arg)?);
            }
            "--library" | "--contract" => {
                index += 1;
                options.library_name = Some(read_value(args, index, arg)?);
            }
            "--pragma" => {
                index += 1;
                options.pragma = Some(read_value(args, index, arg)?);
            }
            "--license" => {
                index += 1;
                options.license = Some(read_value(args, index, arg)?);
            }
            _ if arg.starts_with('-') && arg != "-" => {
                return Err(format!("unknown option \"{arg}\""));
            }
            _ => {
                if options.input.is_some() {
                    return Err(format!("unexpected extra argument \"{arg}\""));
                }
                options.input = Some(arg.clone());
            }
        }
        index += 1;
    }
    Ok(options)
}

fn read_value(args: &[String], index: usize, option: &str) -> Result<String, String> {
    let value = args
        .get(index)
        .ok_or_else(|| format!("option {option} requires a value"))?;
    if value.starts_with('-') {
        return Err(format!("option {option} requires a value"));
    }
    Ok(value.clone())
}

fn read_input(input: &str) -> Result<String, String> {
    if input == "-" {
        let mut buffer = String::new();
        io::stdin()
            .read_to_string(&mut buffer)
            .map_err(|error| error.to_string())?;
        return Ok(buffer);
    }
    fs::read_to_string(input).map_err(|error| error.to_string())
}

fn print_help() {
    println!(
        "solddl

Generate Solidity storage libraries from the SolDDL v0 subset.

Usage:
  solddl generate <schema.sql> [options]
  solddl manifest <schema.sql> [options]
  solddl generate - --library AppStorage

Options:
  -o, --out <path>       Write output to a file.
      --library <name>   Solidity library name. Default: derived from CREATE SCHEMA.
      --contract <name>  Alias for --library.
      --pragma <value>   Solidity pragma. Default: ^0.8.24.
      --license <value>  SPDX license value. Default: MIT.
  -h, --help             Show this help."
    );
}
