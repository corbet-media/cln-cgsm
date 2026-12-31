//! The `cgsm` program: motion generator commands, `schema`, `cgs` root commands, and `run`/`declaration`.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use cgsm::commands;
use cgsm::generator::{KIND, Motion};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["schema", "--check", kind] if *kind != KIND => {
            eprintln!("unknown kind {kind:?}; expected {KIND}");
            ExitCode::FAILURE
        }
        ["schema", what] | ["schema", what @ "--check", _] => {
            cgs::cli::schema_command(what, cgsm::program::schema_files, |kind| match kind {
                KIND => Ok(cgsm::program::brief_schema()),
                other => Err(format!("unknown kind {other:?}; expected {KIND}")),
            })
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
