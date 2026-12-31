//! Conformance tests for `orders/` and the `cgsm` CLI binary:
//! - `orders/` contains 8..=12 ordinary valid `motion.film` orders
//! - every order runs to `Made` with the stand-in engine and contract stand-in parts
//! - running `cgsm` without `CGSM_ENGINE` refuses cleanly with `unavailable`

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use cgs::door::FileDoor;
use cgs::noun::{Declaration, Determinism, KindDecl, Order, OrderId, Styles};
use cgs::store::{OrderState, Store};
use cgsm::program;
use serde_json::{Map, Value, json};

use crate::common::{StaticDoor, World, dir, entry_from_toml, motion, repository};

fn door_for_orders() -> StaticDoor {
    let mut entries = Map::new();
    entries.insert(
        "motion".to_owned(),
        entry_from_toml(
            "cdsm",
            "motion",
            "twos",
            "contract = 1\nabout = \"twos\"\n[fields]\ncadence = \"twos\"\n",
        ),
    );
    entries.insert(
        "graphic".to_owned(),
        entry_from_toml(
            "cdsg",
            "graphic",
            "hd-640",
            "contract = 1\nabout = \"640w\"\n[fields]\ncanvas-width = 640\naspect = \"16:9\"\n",
        ),
    );
    entries.insert(
        "look".to_owned(),
        entry_from_toml(
            "cdsl",
            "look",
            "crisp-light",
            "contract = 1\nabout = \"light\"\n[fields]\nsignature = \"Crisp light ground\"\n",
        ),
    );
    entries.insert(
        "sound".to_owned(),
        entry_from_toml(
            "cdsz",
            "sound",
            "clean-stereo",
            "contract = 1\nabout = \"clean\"\n[fields]\nloudness = -14.0\n",
        ),
    );
    StaticDoor(json!({
        "contract": 1,
        "query": { "kind": "motion.film" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [{ "kind": "own", "source": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
        "pieces": [{ "piece": "cdsm", "commit": "2222222222222222222222222222222222222222" }],
        "rules": {},
        "provenance": {},
        "entries": entries
    }))
}

#[test]
fn orders_validate_and_run_through_standin() {
    let orders_dir = repository("orders");
    let mut files: Vec<_> = std::fs::read_dir(&orders_dir)
        .expect("orders/ directory must exist")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    assert!(
        (8..=12).contains(&files.len()),
        "expected 8..=12 orders in orders/, found {}",
        files.len()
    );

    let schema = jsonschema::validator_for(&program::brief_schema()).unwrap();
    let mut seen_ids: BTreeSet<OrderId> = BTreeSet::new();
    let entries_door = door_for_orders();
    let empty_door = FileDoor::new(repository("tests/it/fixtures/bundle.json"));

    for path in &files {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(path).unwrap();
        let value: Value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|e| panic!("{}: invalid json: {e}", path.display()));
        let brief_val = value.get("brief").expect("order brief");
        if let Err(err) = schema.validate(brief_val) {
            panic!("{}: brief fails schema: {err}", path.display());
        }
        let ord: Order = serde_json::from_value(value)
            .unwrap_or_else(|e| panic!("{}: invalid cgs Order: {e}", path.display()));
        assert!(
            seen_ids.insert(ord.order),
            "{}: duplicate order id",
            path.display()
        );
        assert_eq!(ord.kind, "motion.film");

        let world = World::new(&format!("ord-{name}"));
        let door: &dyn cgs::door::Door = if ord.entries.is_empty() {
            &empty_door
        } else {
            &entries_door
        };
        let outcome = world
            .run_with_door_and_generator(&motion(), door, &ord)
            .unwrap_or_else(|e| panic!("{}: kit refused: {e}", path.display()));
        assert_eq!(
            outcome.state,
            OrderState::Made,
            "{}: {:?}",
            path.display(),
            world.store.rounds(ord.order)
        );
        let created = outcome.creations[0];
        let info = world
            .store
            .info(
                created.creation,
                cgs::store::VersionQuery::Version(created.version),
            )
            .unwrap();
        let roles: Vec<&str> = info.outputs.iter().map(|o| o.role.as_str()).collect();
        assert_eq!(roles, ["film", "poster"], "{}", path.display());
    }

    // Any order in `orders/` or `line/orders/` contracting a Recorded part must state `zone`.
    let line_orders_dir = repository("line/orders");
    let mut all_order_files = files;
    if line_orders_dir.is_dir() {
        for entry in std::fs::read_dir(&line_orders_dir).unwrap().flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e == "json") {
                all_order_files.push(p);
            }
        }
    }
    for path in &all_order_files {
        let ord: Order = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let brief = cgsm::program::Brief::from_map(&ord.brief).unwrap();
        let needs_recorded = brief
            .parts
            .iter()
            .any(|p| matches!(p.kind.as_str(), "image.picture" | "audio.voiceover"));
        if needs_recorded {
            assert!(
                ord.zone.is_some(),
                "{}: contracts a Recorded part (`image.picture` or `audio.voiceover`) without stating `zone`",
                path.display()
            );
        }
    }
}

#[test]
fn conform_generator_accepts_declaration_and_outputs_against_kinds_table() {
    use cgs::middle::conform::{GeneratorRun, conform_generator};

    let bin = env!("CARGO_BIN_EXE_cgsm");
    let work = dir("conform-gen");
    // Build a tiny stand-in engine + part route so `conform_generator` exercises real CLI execution.
    let engine_home = work.join("eng");
    crate::common::write_stand_in_engine(&engine_home, None, None);

    let wrapper = work.join("cgsm-wrap");
    let sandbox_env = if crate::common::cage_supported().is_ok() {
        ""
    } else {
        "CGSM_SANDBOX=none "
    };
    let tool_bin = env!("CARGO_BIN_EXE_cgsm-hyperframes");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nexec env CGSM_ENGINE={} CGSM_TOOL_HYPERFRAMES={} {sandbox_env}{} \"$@\"\n",
            engine_home.display(),
            tool_bin,
            bin
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let dummy_part = work.join("dummy-part");
    let kinds_decl: Vec<KindDecl> = [
        "graphic.chart",
        "graphic.diagram",
        "graphic.icon",
        "graphic.card",
        "graphic.markup",
        "image.picture",
        "sound.effect",
        "audio.voiceover",
    ]
    .iter()
    .map(|kind| KindDecl {
        kind: (*kind).to_owned(),
        brief: json!({ "type": "object" }),
        styles: Styles::none(),
        presets: BTreeMap::new(),
        determinism: Determinism::Repeatable,
        needs: Vec::new(),
        marks: Vec::new(),
        rough: true,
    })
    .collect();
    let decl_payload = serde_json::to_string(&Declaration {
        contract: cgs::CONTRACT,
        letter: "p".to_owned(),
        version: "0.1.0".to_owned(),
        kinds: kinds_decl,
        checks: Vec::new(),
    })
    .unwrap();
    std::fs::write(
        &dummy_part,
        format!(
            "#!/bin/sh\ncase \"$1\" in\n  declaration) printf '%s\\n' '{}' ;;\n  *) exit 0 ;;\nesac\n",
            decl_payload.replace('\'', "'\\''")
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dummy_part, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let part_store = work.join("part-store");
    std::fs::create_dir_all(&part_store).unwrap();
    let routes = work.join("routes.json");
    let route_entries: Vec<Value> = [
        "graphic.chart",
        "graphic.diagram",
        "graphic.icon",
        "graphic.card",
        "graphic.markup",
        "image.picture",
        "sound.effect",
        "audio.voiceover",
    ]
    .iter()
    .map(|kind| json!({ "kind": kind, "program": dummy_part, "store": part_store }))
    .collect();
    std::fs::write(&routes, serde_json::to_vec(&route_entries).unwrap()).unwrap();

    let single_orders = work.join("orders");
    std::fs::create_dir_all(&single_orders).unwrap();
    std::fs::copy(
        repository("orders/01-headline-card.json"),
        single_orders.join("01-headline-card.json"),
    )
    .unwrap();

    let findings = conform_generator(&GeneratorRun {
        program: &wrapper,
        orders: &single_orders,
        door: &repository("tests/it/fixtures/bundle.json"),
        pieces: None,
        clients: None,
        campaigns: None,
        routes: Some(&routes),
        cai: None,
        tools: Some(&repository("tools")),
    })
    .unwrap();
    assert!(
        findings.is_empty(),
        "cgs conform --generator findings: {findings:#?}"
    );
}

#[test]
fn cli_declaration_schema_check_and_missing_engine_refusal() {
    let bin = env!("CARGO_BIN_EXE_cgsm");

    let schema_check = Command::new(bin)
        .args(["schema", "--check"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        schema_check.status.success(),
        "cgsm schema --check failed: {}",
        String::from_utf8_lossy(&schema_check.stderr)
    );

    let schema_check_kind = Command::new(bin)
        .args(["schema", "--check", "motion.film"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        schema_check_kind.status.success(),
        "cgsm schema --check motion.film failed: {}",
        String::from_utf8_lossy(&schema_check_kind.stderr)
    );

    // Verify `pack --entries <file> --out <file>` succeeds and emits valid entries map.
    let pack_work = dir("pack-entries");
    let entries_file = pack_work.join("entries.json");
    std::fs::write(&entries_file, r#"{"motion":"twos"}"#).unwrap();
    let packed_order = pack_work.join("order.json");
    let pack_out = Command::new(bin)
        .args([
            "pack",
            repository("examples/hello").to_str().unwrap(),
            "--entries",
            entries_file.to_str().unwrap(),
            "--out",
            packed_order.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        pack_out.status.success(),
        "cgsm pack --entries failed: {}",
        String::from_utf8_lossy(&pack_out.stderr)
    );
    let packed: Value = serde_json::from_slice(&std::fs::read(&packed_order).unwrap()).unwrap();
    assert_eq!(packed["entries"]["motion"], "twos");

    let decl = Command::new(bin).arg("declaration").output().unwrap();
    assert!(decl.status.success());
    let decl_json: Value = serde_json::from_slice(&decl.stdout).unwrap();
    assert_eq!(decl_json["letter"], "m");
    assert_eq!(decl_json["kinds"][0]["kind"], "motion.film");
    assert_eq!(decl_json["kinds"][0]["rough"], true);

    let work = dir("missing-engine-cli");
    let dummy_bin = work.join("dummy-part");
    let kinds_decl: Vec<KindDecl> = [
        "graphic.chart",
        "graphic.diagram",
        "graphic.icon",
        "graphic.card",
        "graphic.markup",
        "image.picture",
        "sound.effect",
        "audio.voiceover",
    ]
    .iter()
    .map(|kind| KindDecl {
        kind: (*kind).to_owned(),
        brief: json!({ "type": "object" }),
        styles: Styles::none(),
        presets: BTreeMap::new(),
        determinism: Determinism::Repeatable,
        needs: Vec::new(),
        marks: Vec::new(),
        rough: true,
    })
    .collect();
    let decl_payload = serde_json::to_string(&Declaration {
        contract: cgs::CONTRACT,
        letter: "p".to_owned(),
        version: "0.1.0".to_owned(),
        kinds: kinds_decl,
        checks: Vec::new(),
    })
    .unwrap();
    std::fs::write(
        &dummy_bin,
        format!(
            "#!/bin/sh\ncase \"$1\" in\n  declaration) printf '%s\\n' '{}' ;;\n  *) exit 0 ;;\nesac\n",
            decl_payload.replace('\'', "'\\''")
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&dummy_bin).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&dummy_bin, perms).unwrap();
    }
    let routes = work.join("routes.json");
    let part_store = work.join("part-store");
    std::fs::create_dir_all(&part_store).unwrap();
    let route_entries: Vec<Value> = [
        "graphic.chart",
        "graphic.diagram",
        "graphic.icon",
        "graphic.card",
        "graphic.markup",
        "image.picture",
        "sound.effect",
        "audio.voiceover",
    ]
    .iter()
    .map(|kind| json!({ "kind": kind, "program": dummy_bin, "store": part_store }))
    .collect();
    std::fs::write(&routes, serde_json::to_vec(&route_entries).unwrap()).unwrap();
    let store = work.join("store");
    let first_order = Path::new(env!("CARGO_MANIFEST_DIR")).join("orders/01-headline-card.json");
    let run = Command::new(bin)
        .env_remove("CGSM_ENGINE")
        .args([
            "run",
            "--order",
            first_order.to_str().unwrap(),
            "--store",
            store.to_str().unwrap(),
            "--door",
            repository("tests/it/fixtures/bundle.json")
                .to_str()
                .unwrap(),
            "--routes",
            routes.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        run.status.code(),
        Some(1),
        "expected exit 1 without CGSM_ENGINE, got {:?}\nstdout: {}\nstderr: {}",
        run.status.code(),
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        combined.contains("unavailable") && combined.contains("CGSM_ENGINE"),
        "expected unavailable mentioning CGSM_ENGINE, got:\n{combined}"
    );
}
