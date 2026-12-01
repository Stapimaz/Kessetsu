//! Friction reported by fresh-context agents designing the amplifier
//! assignment through MCP; each test pins the fix.

mod common;

use common::TestWorkspace;
use kessetsu_core::{
    CompileOptions, bench::compose_bench, capabilities::capability_manifest, compile_source,
    simulation::NgspiceRunner, spice_import::import_spice,
};
use serde_json::Value;

const DIVIDER: &str = "\
net GND
net MID
source V1 10V
resistor R1 1k
resistor R2 1k
connect V1.plus to R1.p1
connect R1.p2 to MID
connect R2.p1 to MID
connect R2.p2 to GND
connect V1.minus to GND
simulate op
assert value(V(MID)) > 4.9V
";

#[test]
fn utf8_byte_order_mark_is_not_source_text() {
    let with_bom = format!("\u{feff}{DIVIDER}");
    let report = compile_source(&with_bom, CompileOptions::default());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let bench = "\u{feff}dut Half\nnet GND\nnet IN\nnet OUT\nsource V1 10V\nuse Half U1\nconnect V1.plus to IN\nconnect V1.minus to GND\nconnect U1.a to IN\nconnect U1.b to OUT\nconnect U1.g to GND\nsimulate op\nassert value(V(OUT)) > 4.9V\n";
    let design = "\u{feff}module Half(a, b, g) {\n  resistor R1 1k\n  resistor R2 1k\n  connect R1.p1 to a\n  connect R1.p2 to b\n  connect R2.p1 to b\n  connect R2.p2 to g\n}\n";
    let composition = compose_bench(bench, design).expect("BOM files compose");
    // Identities hash the exact bytes supplied, BOM included.
    assert_ne!(
        composition.design_sha256,
        compose_bench(&bench[3..], &design[3..])
            .unwrap()
            .design_sha256
    );

    let imported =
        import_spice("\u{feff}* divider\nV1 in 0 DC 10\nR1 in out 1k\nR2 out 0 1k\n.op\n.end\n");
    assert!(!imported.has_errors(), "{:?}", imported.diagnostics);
}

#[test]
fn capabilities_list_every_builtin_model_with_its_card() {
    let manifest = serde_json::to_value(capability_manifest("kessetsu.cli.v1")).unwrap();
    let models = manifest["language"]["builtin_models"]
        .as_array()
        .expect("model list");
    assert_eq!(models.len(), 37);
    let bd139 = models
        .iter()
        .find(|model| model["name"] == "BD139")
        .expect("BD139 listed");
    assert_eq!(bd139["component"], "transistor");
    assert_eq!(bd139["polarity"], "npn");
    assert!(
        bd139["card"]
            .as_str()
            .unwrap()
            .starts_with(".model BD139 NPN (IS=")
    );
    let lm358 = models
        .iter()
        .find(|model| model["name"] == "LM358")
        .unwrap();
    assert_eq!(lm358["component"], "opamp");
    assert!(lm358.get("polarity").is_none());
}

#[test]
fn test_reports_extra_measurements_and_operating_point_without_grading_them() {
    if !NgspiceRunner::discover().executable().exists() {
        eprintln!("ngspice not available; skipping CLI measurement checks");
        return;
    }
    let workspace = TestWorkspace::new("agent-friction-measure");
    let design = workspace.write("divider.kess", DIVIDER);
    let design = design.to_str().unwrap();

    let output = workspace.run_cli(&[
        "--format",
        "json",
        "test",
        design,
        "--force",
        "--measure",
        "value(I(R1))",
        "--measure",
        "value(V(NOPE))",
    ]);
    let json: Value = serde_json::from_slice(&output.stdout).expect("json");
    assert_eq!(json["status"], "success", "{json}");
    assert!((json["measurements"]["value(I(R1))"].as_f64().unwrap() - 0.005).abs() < 1e-9);
    // A broken extra measurement is a warning and does not change the verdict.
    assert!(
        json["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "KES-S003" && d["severity"] == "warning")
    );

    let plain = workspace.run_cli(&["--format", "json", "test", design, "--force"]);
    let json: Value = serde_json::from_slice(&plain.stdout).expect("json");
    assert!(
        (json["measurements"]["V(MID)"].as_f64().unwrap() - 5.0).abs() < 1e-9,
        "{json}"
    );
}

#[test]
fn reports_name_a_stdin_design_by_its_source_name() {
    if !NgspiceRunner::discover().executable().exists() {
        return;
    }
    let workspace = TestWorkspace::new("agent-friction-report");
    let report = workspace.path().join("report.md");
    let output = workspace.run_cli_with_stdin(
        &[
            "test",
            "-",
            "--source-name",
            "design.kess",
            "--report",
            report.to_str().unwrap(),
        ],
        DIVIDER,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let markdown = std::fs::read_to_string(&report).unwrap();
    assert!(
        markdown.contains("- **Design:** `design.kess` (sha256:"),
        "{markdown}"
    );
}
