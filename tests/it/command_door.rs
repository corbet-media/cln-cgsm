//! Real `cds door` integration test (`CommandDoor`).
//! Skipped with a clear message when the `cds` binary / pieces env vars are not set (as in CI).

use std::path::PathBuf;
use std::process::Command;

use cgs::door::{Bundle, CommandDoor};
use cgs::store::OrderState;
use cgsm::generator::KIND;
use serde_json::json;

use crate::common::{World, brief, motion, order};

fn env_path(names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(std::env::var_os).map(PathBuf::from)
}

#[test]
fn real_cds_door_runs_motion_film_order_when_configured() {
    let Some(cds_bin) = env_path(&["CDS_BIN", "CDS_DOOR_BIN", "CGS_CDS_BIN"]) else {
        eprintln!(
            "skipping real_cds_door_runs_motion_film_order_when_configured: CDS_BIN / CDS_DOOR_BIN / CGS_CDS_BIN is not set"
        );
        return;
    };
    let Some(pieces_dir) = env_path(&["CDS_PIECES", "CDS_PIECES_DIR", "CGS_CDS_PIECES"]) else {
        eprintln!(
            "skipping real_cds_door_runs_motion_film_order_when_configured: CDS_PIECES / CDS_PIECES_DIR / CGS_CDS_PIECES is not set"
        );
        return;
    };
    if !cds_bin.is_file() || !pieces_dir.is_dir() {
        eprintln!(
            "skipping real_cds_door_runs_motion_film_order_when_configured: cds binary ({}) or pieces ({}) absent",
            cds_bin.display(),
            pieces_dir.display()
        );
        return;
    }

    // 1. Direct `cds door --kind motion.film --pieces ...` emits a valid Bundle.
    let raw = Command::new(&cds_bin)
        .args([
            "door",
            "--kind",
            KIND,
            "--pieces",
            pieces_dir.to_str().unwrap(),
        ])
        .output()
        .expect("cds door command executes");
    assert!(
        raw.status.success(),
        "cds door failed: {}",
        String::from_utf8_lossy(&raw.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&raw.stdout).unwrap();
    let bundle = Bundle::from_value(value).unwrap();
    let sources: Vec<&str> = bundle.layers().iter().map(|l| l.source.as_str()).collect();
    assert!(
        sources.contains(&"cdsm"),
        "expected cdsm layer from cds door, got {sources:?}"
    );

    // 2. Running an order through `cgs::door::CommandDoor` succeeds end-to-end.
    let door = CommandDoor::new(&cds_bin).with_pieces(&pieces_dir);
    let world = World::new("real-cds-door");
    let ord = order("motion.film", brief(json!({})), json!([]), None);
    let outcome = world
        .run_with_door_and_generator(&motion(), &door, &ord)
        .unwrap();
    assert_eq!(outcome.state, OrderState::Made, "{:?}", outcome.reasons);
}
