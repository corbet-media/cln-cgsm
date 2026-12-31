//! The integration tests: a stand-in engine for everything, the real one where `CGSM_ENGINE` is
//! set.

mod cage;
mod checks;
mod command_door;
mod common;
mod conform;
mod flow;
mod parts;
mod parts_contract;
mod real;
mod sound;
mod style;

/// The root answers it; this program chooses its commands itself and must pass the word on.
#[test]
fn the_program_says_its_version() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cgsm"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).starts_with("cgsm "),
        "{out:?}"
    );
}
