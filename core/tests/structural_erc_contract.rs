//! Structural ERC: topologies whose DC operating point is undefined.
//!
//! Ngspice either fails on these with a singular matrix or silently returns a
//! pseudo-transient artifact (for example 1 mA into an isolated 1 uF reads
//! 10 mV). Kessetsu must report them before simulation, with source names.

use kessetsu_core::{
    CompileOptions, compile_source, compiler::CompileReport, compiler::DiagnosticSeverity,
};

fn compile(source: &str) -> CompileReport {
    compile_source(source, CompileOptions::default())
}

fn codes(report: &CompileReport, severity: DiagnosticSeverity) -> Vec<String> {
    report
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == severity)
        .map(|diagnostic| diagnostic.code.clone())
        .collect()
}

fn message(report: &CompileReport, code: &str) -> String {
    report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == code)
        .unwrap_or_else(|| panic!("expected {code}: {:?}", report.diagnostics))
        .message
        .clone()
}

const CAPACITOR_ONLY_NODE: &str = "\
net GND
net IN
net MID
source V1 5V
capacitor C1 1uF
capacitor C2 1uF
connect V1.plus to IN
connect V1.minus to GND
connect C1.p1 to IN
connect C1.p2 to MID
connect C2.p1 to MID
connect C2.p2 to GND
";

#[test]
fn capacitor_only_node_has_no_dc_path_for_operating_point() {
    let report = compile(&format!("{CAPACITOR_ONLY_NODE}simulate op\n"));
    assert_eq!(codes(&report, DiagnosticSeverity::Error), ["KES-E010"]);
    let text = message(&report, "KES-E010");
    assert!(text.contains("net MID (C1.p2, C2.p1)"), "{text}");
    assert!(
        report.spice_netlist.is_none(),
        "errors must block SPICE output"
    );
}

#[test]
fn uic_transient_and_initial_conditions_do_not_need_a_dc_path() {
    let uic = compile(&format!("{CAPACITOR_ONLY_NODE}simulate tran 1us 1ms uic\n"));
    assert!(!uic.has_errors(), "{:?}", uic.diagnostics);
    assert_eq!(codes(&uic, DiagnosticSeverity::Warning), ["KES-E010"]);

    let held = compile(&format!(
        "{CAPACITOR_ONLY_NODE}initial V(MID) = 1V\nsimulate tran 1us 1ms\n"
    ));
    assert!(!held.has_errors(), "{:?}", held.diagnostics);
    assert!(
        !held.diagnostics.iter().any(|d| d.code == "KES-E010"),
        "an initial condition holds the net during the DC solve: {:?}",
        held.diagnostics
    );
}

#[test]
fn current_source_into_isolated_capacitor_is_rejected() {
    let report = compile(
        "\
net GND
net A
current_source I1 1mA
capacitor C1 1uF
resistor R1 1k
source V1 1V
connect I1.plus to GND
connect I1.minus to A
connect C1.p1 to A
connect C1.p2 to GND
connect V1.plus to R1.p1
connect R1.p2 to GND
connect V1.minus to GND
simulate op
",
    );
    assert_eq!(codes(&report, DiagnosticSeverity::Error), ["KES-E010"]);
    assert!(message(&report, "KES-E010").contains("net A (C1.p1, I1.minus)"));
}

#[test]
fn mosfet_gate_driven_only_through_a_capacitor_floats() {
    let report = compile(
        "\
net GND
net VDD
net DRIVE
net GATE
source VD 5V
source VG 3V
capacitor CG 1uF
mosfet M1 2N7000
resistor RD 1k
connect VD.plus to VDD
connect VD.minus to GND
connect VG.plus to DRIVE
connect VG.minus to GND
connect CG.p1 to DRIVE
connect CG.p2 to GATE
connect M1.g to GATE
connect RD.p1 to VDD
connect RD.p2 to M1.d
connect M1.s to GND
simulate op
",
    );
    assert_eq!(codes(&report, DiagnosticSeverity::Error), ["KES-E010"]);
    assert!(message(&report, "KES-E010").contains("net GATE"));
}

#[test]
fn builtin_and_typed_opamp_ac_coupled_inputs_require_dc_bias_while_external_remains_opaque() {
    // Built-in op-amps (KESSETSU_OPAMP_V1, V2, LM358, TL072) and typed
    // `subcircuit opamp` macromodels have infinite DC input impedance on in_p,
    // in_n, vcc, and vee (only `out` is voltage-driven), so an AC-coupled input
    // without a bias resistor to GND must fail ERC with KES-E010.
    let ac_coupled = "\
net GND
net VCC
net VEE
net IN
net X
net OUT
source VP 12V
source VN 12V
source VIN sine(0V, 1V, 1kHz)
capacitor C1 1uF
opamp U1
connect VP.plus to VCC
connect VP.minus to GND
connect VN.plus to GND
connect VN.minus to VEE
connect VIN.plus to IN
connect VIN.minus to GND
connect C1.p1 to IN
connect C1.p2 to X
connect U1.in_p to X
connect U1.in_n to OUT
connect U1.out to OUT
connect U1.vcc to VCC
connect U1.vee to VEE
simulate tran 10us 2ms
";
    let report = compile(ac_coupled);
    assert_eq!(codes(&report, DiagnosticSeverity::Error), ["KES-E010"]);
    assert!(
        message(&report, "KES-E010").contains("net X"),
        "{:?}",
        report.diagnostics
    );

    // Typed user `subcircuit opamp` also catches floating inputs.
    let typed_user = format!(
        "subcircuit opamp UserOp (in_p,in_n,vcc,vee,out) version=1.0.0 license=MIT gain=100k bandwidth=1MHz\n{}",
        ac_coupled.replace("opamp U1", "opamp U1 UserOp")
    );
    let typed_report = compile(&typed_user);
    assert_eq!(
        codes(&typed_report, DiagnosticSeverity::Error),
        ["KES-E010"]
    );

    // Adding a DC bias resistor on the AC-coupled input resolves KES-E010.
    let biased = format!(
        "{ac_coupled}resistor RBIAS 100k\nconnect RBIAS.p1 to X\nconnect RBIAS.p2 to GND\n"
    );
    let biased_report = compile(&biased);
    assert!(
        !biased_report.has_errors(),
        "{:?}",
        biased_report.diagnostics
    );
    assert!(
        !biased_report
            .diagnostics
            .iter()
            .any(|d| d.code == "KES-E010")
    );

    // External subcircuit op-amps have unknown internals and remain opaque.
    let ext_lib = b".subckt EXT_OPAMP in_p in_n vcc vee out\nRin in_p 0 1Meg\nEout out 0 in_p in_n 100k\n.ends EXT_OPAMP\n";
    let ext_sha = {
        use sha2::Digest;
        format!("{:x}", sha2::Sha256::digest(ext_lib))
    };
    let ext_source = format!(
        "external_subcircuit opamp ExtOp (in_p,in_n,vcc,vee,out) file=\"models/ext_op.lib\" entry=EXT_OPAMP sha256={ext_sha} version=1.0.0 license=MIT source=\"Test fixture\" simulator=ngspice redistribution=permitted\n{}",
        ac_coupled.replace("opamp U1", "opamp U1 ExtOp")
    );
    let mut resources = kessetsu_core::models::ExternalModelResources::new();
    resources.insert("models/ext_op.lib".to_string(), ext_lib.to_vec());
    let ext_report = kessetsu_core::compiler::compile_source_with_resources(
        &ext_source,
        CompileOptions::default(),
        &resources,
    );
    assert!(!ext_report.has_errors(), "{:?}", ext_report.diagnostics);
    assert!(!ext_report.diagnostics.iter().any(|d| d.code == "KES-E010"));
}

#[test]
fn circuit_without_any_ground_net_reports_kes_e010() {
    let report = compile(
        "\
net A
net B
resistor R1 1k
resistor R2 1k
connect R1.p1, R2.p1 to A
connect R1.p2, R2.p2 to B
simulate op
",
    );
    assert_eq!(codes(&report, DiagnosticSeverity::Error), ["KES-E010"]);
    let text = message(&report, "KES-E010");
    assert!(text.contains("no connected GND net"), "{text}");
}

#[test]
fn parallel_unequal_voltage_sources_form_a_loop() {
    let report = compile(
        "\
net GND
net A
source V1 5V
source V2 3V
resistor R1 1k
connect V1.plus to A
connect V1.minus to GND
connect V2.plus to A
connect V2.minus to GND
connect R1.p1 to A
connect R1.p2 to GND
simulate op
",
    );
    assert_eq!(codes(&report, DiagnosticSeverity::Error), ["KES-E011"]);
    assert!(message(&report, "KES-E011").contains("V1, V2 form a closed loop"));
}

const SOURCE_ACROSS_INDUCTOR: &str = "\
net GND
net IN
net OUT
source V1 ac(1V)
inductor L1 1m
inductor L2 4m
couple K1 L1 L2 0.99
resistor RL 1k
connect V1.plus to IN
connect V1.minus to GND
connect L1.p1 to IN
connect L1.p2 to GND
connect L2.p1 to OUT
connect L2.p2 to GND
connect RL.p1 to OUT
connect RL.p2 to GND
";

#[test]
fn source_across_inductor_depends_on_what_the_analysis_reports() {
    // Operating point: the inductor shorts the source at DC.
    let op = compile(&format!("{SOURCE_ACROSS_INDUCTOR}simulate op\n"));
    assert_eq!(codes(&op, DiagnosticSeverity::Error), ["KES-E011"]);
    assert!(message(&op, "KES-E011").contains("V1, L1"));

    // Linear AC-only: the small-signal result does not depend on the bias.
    let ac = compile(&format!(
        "{SOURCE_ACROSS_INDUCTOR}simulate ac dec 10 100Hz 100kHz\n"
    ));
    assert!(!ac.has_errors(), "{:?}", ac.diagnostics);
    assert_eq!(codes(&ac, DiagnosticSeverity::Warning), ["KES-E011"]);

    // AC with a nonlinear device linearizes around an undefined bias point.
    let nonlinear = compile(&format!(
        "{SOURCE_ACROSS_INDUCTOR}diode D1 1N4148\nconnect D1.p1 to OUT\nconnect D1.p2 to GND\nsimulate ac dec 10 100Hz 100kHz\n"
    ));
    assert_eq!(codes(&nonlinear, DiagnosticSeverity::Error), ["KES-E011"]);
}

#[test]
fn shorted_inductor_has_undefined_branch_current() {
    let report = compile(
        "\
net GND
net A
source V1 1V
resistor R1 1k
inductor L1 1m
connect V1.plus to A
connect V1.minus to GND
connect R1.p1 to A
connect R1.p2 to GND
connect L1.p1 to A
connect L1.p2 to A
simulate op
",
    );
    assert_eq!(codes(&report, DiagnosticSeverity::Error), ["KES-E011"]);
    assert!(message(&report, "KES-E011").contains("Inductor L1 has both terminals"));
}

#[test]
fn dangling_net_is_a_warning_that_does_not_block_output() {
    let report = compile(
        "\
net GND
net A
net DEAD
source V1 5V
resistor R1 1k
resistor R2 1k
connect V1.plus to A
connect V1.minus to GND
connect R1.p1 to A
connect R1.p2 to GND
connect R2.p1 to A
connect R2.p2 to DEAD
simulate op
",
    );
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    assert_eq!(codes(&report, DiagnosticSeverity::Warning), ["KES-E012"]);
    assert!(message(&report, "KES-E012").contains("net DEAD (R2.p2)"));
    assert!(report.spice_netlist.is_some());
}

#[test]
fn structural_checks_stay_quiet_when_the_graph_is_already_invalid() {
    let report = compile(
        "\
net GND
net A
source V1 5V
connect V1.plus to A
connect V1.minus to GND
connect R9.p1 to A
simulate op
",
    );
    let all: Vec<_> = report.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert!(all.contains(&"KES-E002"), "{all:?}");
    assert!(
        !all.iter()
            .any(|code| matches!(*code, "KES-E010" | "KES-E011" | "KES-E012")),
        "{all:?}"
    );
}

#[test]
fn shipped_examples_have_no_structural_findings() {
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples");
    let mut checked = 0;
    for entry in std::fs::read_dir(&examples).expect("examples directory") {
        let path = entry.expect("example entry").path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("kess") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("example source");
        let report = compile(&source);
        let structural: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "KES-E010" | "KES-E011" | "KES-E012"))
            .collect();
        assert!(structural.is_empty(), "{}: {structural:?}", path.display());
        checked += 1;
    }
    assert!(
        checked >= 10,
        "expected the shipped example corpus, found {checked}"
    );
}

#[test]
fn unconnected_module_port_is_named_in_the_dangling_warning() {
    let report = compile(
        "\
module divider(top, bottom) {
  resistor RT 10k
  resistor RB 10k
  connect top to RT.p1
  connect RT.p2 to RB.p1
  connect RB.p2 to bottom
}
net GND
net VIN
source V1 5V
use divider DIV1
connect V1.plus to VIN
connect V1.minus to GND
connect DIV1.top to VIN
simulate op
",
    );
    let warnings: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.code == "KES-E012")
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(warnings.len(), 1, "{:?}", report.diagnostics);
    assert!(
        warnings[0].contains("module port DIV1.bottom"),
        "{}",
        warnings[0]
    );
}
