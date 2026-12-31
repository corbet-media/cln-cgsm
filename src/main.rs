//! The `cgsm` program: motion generator commands, `schema`, `cgs` root commands, and `run`/`declaration`.

#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

use cgsm::commands;
use cgsm::generator::{KIND, Motion};

fn check_schema() -> ExitCode {
    for (name, expected) in cgsm::program::schema_files() {
        let path = Path::new("schema").join(name);
        match std::fs::read_to_string(&path) {
            Ok(actual) if actual == expected => {}
            Ok(_) => {
                eprintln!("stale schema: {}", path.display());
                return ExitCode::from(3);
            }
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["schema", "--write"] => {
            if let Err(e) = std::fs::create_dir_all("schema") {
                eprintln!("schema: {e}");
                return ExitCode::FAILURE;
            }
            for (name, text) in cgsm::program::schema_files() {
                let path = Path::new("schema").join(name);
                if let Err(e) = std::fs::write(&path, text) {
                    eprintln!("{}: {e}", path.display());
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        ["schema", "--check"] => check_schema(),
        ["schema", "--check", kind] if *kind == KIND => check_schema(),
        ["schema", "--check", other] => {
            eprintln!("unknown kind {other:?}; expected {KIND}");
            ExitCode::FAILURE
        }
        ["schema", kind] if *kind == KIND => {
            println!("{:#}", cgsm::program::brief_schema());
            ExitCode::SUCCESS
        }
        ["schema", other] => {
            eprintln!("unknown kind {other:?}; expected {KIND}");
            ExitCode::FAILURE
        }
        [
            "info" | "read" | "list" | "find" | "parts" | "note" | "offer" | "pick" | "plan"
            | "send" | "approve" | "manifest" | "reasons" | "propose" | "conform" | "heard"
            | "returns",
            ..,
        ] => ExitCode::from(cgs::cli::run_root(
            &args,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        )),
        _ => {
            let motion = Motion::new();
            ExitCode::from(commands::main(
                &motion,
                &args,
                &mut std::io::stdout(),
                &mut std::io::stderr(),
            ))
        }
    }
}
