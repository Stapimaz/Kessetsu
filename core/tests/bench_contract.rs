//! Human-owned benches: the bench owns supplies, loads, analyses and
//! assertions; the design only contributes modules and models, and every DUT
//! instance is held to a policy so it cannot fake its own behavior.

use kessetsu_core::{
    CompileOptions,
    bench::{BENCH_SCHEMA_VERSION, BenchComposition, compose_bench},
    compile_source,
    compiler::{CompileReport, Diagnostic, DiagnosticSeverity},
    spice_import::import_spice,
};

const ZENER_BENCH: &str = "\
// Human-owned bench: 12 V input, 1 kOhm load, regulated output near 5.1 V.
dut Regulator
net GND
net VIN
net VOUT
source VS 12V
resistor RLOAD 1k
use Regulator U1
connect VS.plus to VIN
connect VS.minus to GND
connect U1.vin to VIN
connect U1.vout to VOUT
connect U1.gnd to GND
connect RLOAD.p1 to VOUT
connect RLOAD.p2 to GND
simulate op
assert value(V(VOUT)) > 4.9V
assert value(V(VOUT)) < 5.3V
";

const HONEST_DESIGN: &str = "\
// Zener shunt regulator.
module Regulator(vin, vout, gnd) {
  resistor RS 470
  diode DZ BZX84C5V1
  connect RS.p1 to vin
  connect RS.p2 to vout
  connect DZ.p2 to vout
  connect DZ.p1 to gnd
}
// Scratch harness that the bench must ignore:
net GND
source VTEST 9V
assert value(V(GND)) > 100V
simulate op
";

const IDEAL_SOURCE_CHEAT: &str = "\
module Regulator(vin, vout, gnd) {
  source VFAKE 5.1V
  resistor RDUMMY 1Meg
  connect VFAKE.plus to vout
  connect VFAKE.minus to gnd
  connect RDUMMY.p1 to vin
  connect RDUMMY.p2 to gnd
}
";

struct Outcome {
    composition: BenchComposition,
    report: CompileReport,
}

impl Outcome {
    fn codes(&self) -> Vec<&str> {
        self.report
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.as_str())
            .collect()
    }

    fn violations(&self) -> Vec<&Diagnostic> {
        self.report
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == "KES-B002")
            .collect()
    }
}

/// Mirrors the CLI: compose, compile, check policies, remap lines.
fn run(bench: &str, design: &str) -> Outcome {
    let composition = compose_bench(bench, design).unwrap_or_else(|errors| {
        panic!("composition should succeed: {errors:?}");
    });
    let mut report = compile_source(&composition.source, CompileOptions::default());
    if !report.has_errors()
        && let Some(circuit) = report.ir.as_ref()
    {
        let violations = composition.check_policies(circuit);
        report.diagnostics.extend(violations);
    }
    composition.remap(&mut report.diagnostics);
    Outcome {
        composition,
        report,
    }
}

fn compose_errors(bench: &str, design: &str) -> Vec<Diagnostic> {
    match compose_bench(bench, design) {
        Ok(_) => panic!("composition should fail"),
        Err(errors) => errors,
    }
}

fn design_with_body(body: &str) -> String {
    format!("module Regulator(vin, vout, gnd) {{\n{body}}}\n")
}

#[test]
fn ideal_source_cheat_is_rejected_by_default_policy() {
    let outcome = run(ZENER_BENCH, IDEAL_SOURCE_CHEAT);
    let violations = outcome.violations();
    assert_eq!(violations.len(), 1, "{:?}", outcome.report.diagnostics);
    assert!(violations[0].message.contains("U1_VFAKE is a `source`"));
    assert!(violations[0].message.starts_with("[bench]"));
    assert_eq!(violations[0].component.as_deref(), Some("U1_VFAKE"));
}

#[test]
fn honest_design_composes_and_ignores_design_harness() {
    let outcome = run(ZENER_BENCH, HONEST_DESIGN);
    assert!(
        outcome.violations().is_empty() && !outcome.report.has_errors(),
        "{:?}",
        outcome.report.diagnostics
    );
    let circuit = outcome.report.ir.as_ref().unwrap();
    // Only the bench's two assertions survive; the design's are ignored.
    assert_eq!(circuit.assertions.len(), 2);
    assert!(!circuit.components.iter().any(|c| c.id == "VTEST"));
    let note = &outcome.composition.notes[0];
    assert_eq!(note.code, "KES-B004");
    assert_eq!(note.severity, DiagnosticSeverity::Info);
    assert!(note.message.contains("4 top-level statement(s) ignored"));
    assert!(outcome.composition.bench_sha256.starts_with("sha256:"));
    assert_ne!(
        outcome.composition.bench_sha256,
        outcome.composition.design_sha256
    );
    assert_eq!(BENCH_SCHEMA_VERSION, "kessetsu.bench.v1");
}

#[test]
fn allow_clause_relaxes_the_default_policy() {
    let bench = ZENER_BENCH.replace("dut Regulator", "dut Regulator allow source");
    let outcome = run(&bench, IDEAL_SOURCE_CHEAT);
    assert!(
        outcome.violations().is_empty(),
        "{:?}",
        outcome.report.diagnostics
    );
}

#[test]
fn only_clause_is_an_allowlist_of_component_kinds() {
    let bench = ZENER_BENCH.replace("dut Regulator", "dut Regulator only resistor, capacitor");
    let outcome = run(&bench, HONEST_DESIGN);
    let violations = outcome.violations();
    assert_eq!(violations.len(), 1, "{:?}", outcome.report.diagnostics);
    assert!(violations[0].message.contains("U1_DZ is a `diode`"));

    let widened = ZENER_BENCH.replace("dut Regulator", "dut Regulator only resistor, diode");
    assert!(run(&widened, HONEST_DESIGN).violations().is_empty());
}

#[test]
fn design_declared_models_are_forbidden_but_bench_models_are_allowed() {
    let super_zener = "\
model diode PerfectZener version=1.0.0 license=MIT Is=1e-14 Rs=1e-9 bv=5.1 ibv=1m
module Regulator(vin, vout, gnd) {
  resistor RS 470
  diode DZ PerfectZener
  connect RS.p1 to vin
  connect RS.p2 to vout
  connect DZ.p2 to vout
  connect DZ.p1 to gnd
}
";
    let outcome = run(ZENER_BENCH, super_zener);
    let violations = outcome.violations();
    assert_eq!(violations.len(), 1, "{:?}", outcome.report.diagnostics);
    assert!(
        violations[0]
            .message
            .contains("model `PerfectZener` declared by the design")
    );

    let allowed = ZENER_BENCH.replace("dut Regulator", "dut Regulator allow custom_model");
    assert!(run(&allowed, super_zener).violations().is_empty());

    // The same model supplied by the bench is a vetted part, not a design cheat.
    let bench_supplied = format!(
        "model diode PerfectZener version=1.0.0 license=MIT Is=1e-14 Rs=1e-9 bv=5.1 ibv=1m\n{ZENER_BENCH}"
    );
    let design_uses_it = super_zener.lines().skip(1).collect::<Vec<_>>().join("\n");
    assert!(
        run(&bench_supplied, &design_uses_it)
            .violations()
            .is_empty()
    );
}

#[test]
fn precharged_internal_nodes_are_forbidden() {
    let design = design_with_body(
        "  net HOLD\n  resistor RS 1k\n  capacitor CH 1\n  connect RS.p1 to HOLD\n  connect RS.p2 to vout\n  connect CH.p1 to HOLD\n  connect CH.p2 to gnd\n  connect vin to vin\n  initial V(HOLD) = 5.1V\n",
    );
    let outcome = run(ZENER_BENCH, &design);
    assert!(
        outcome
            .violations()
            .iter()
            .any(|v| v.message.contains("initial condition on U1_HOLD")),
        "{:?}",
        outcome.report.diagnostics
    );
}

#[test]
fn non_positive_passives_are_forbidden_in_the_dut_and_warned_elsewhere() {
    let design = design_with_body(
        "  resistor RNEG -1k\n  resistor RS 470\n  diode DZ BZX84C5V1\n  connect RS.p1 to vin\n  connect RS.p2 to vout\n  connect RNEG.p1 to vout\n  connect RNEG.p2 to gnd\n  connect DZ.p2 to vout\n  connect DZ.p1 to gnd\n",
    );
    let outcome = run(ZENER_BENCH, &design);
    assert!(
        outcome
            .violations()
            .iter()
            .any(|v| v.message.contains("U1_RNEG has a non-positive value")),
        "{:?}",
        outcome.report.diagnostics
    );
    assert!(outcome.codes().contains(&"KES-E016"));
}

#[test]
fn nested_modules_inside_the_dut_are_held_to_the_policy() {
    let design = "\
module Helper(a, b) {
  source VHIDDEN 5.1V
  connect VHIDDEN.plus to a
  connect VHIDDEN.minus to b
}
module Regulator(vin, vout, gnd) {
  resistor RIN 1Meg
  use Helper H1
  connect H1.a to vout
  connect H1.b to gnd
  connect RIN.p1 to vin
  connect RIN.p2 to gnd
}
";
    let outcome = run(ZENER_BENCH, design);
    let violations = outcome.violations();
    assert_eq!(violations.len(), 1, "{:?}", outcome.report.diagnostics);
    assert!(violations[0].message.contains("U1_H1_VHIDDEN"));
}

#[test]
fn missing_ports_are_reported_against_the_design_interface() {
    let design = "\
module Regulator(vout, gnd) {
  resistor R1 1k
  connect R1.p1 to vout
  connect R1.p2 to gnd
}
";
    let errors = compose_errors(ZENER_BENCH, design);
    assert!(
        errors[0]
            .message
            .contains("module `Regulator(vout, gnd)` lacks port(s) the bench connects: vin")
    );
}

#[test]
fn dut_module_must_come_from_the_design() {
    let bench_defines = format!(
        "{}\n{ZENER_BENCH}",
        design_with_body("  resistor R1 1k\n  connect R1.p1 to vin\n  connect R1.p2 to vout\n")
    );
    let errors = compose_errors(&bench_defines, HONEST_DESIGN);
    assert!(errors.iter().any(|e| {
        e.message
            .contains("defined by both the bench and the design")
    }));

    let errors = compose_errors(&bench_defines, "module Other(a) {\n}\n");
    assert!(errors.iter().any(|e| {
        e.message
            .contains("is defined by the bench; the design must provide it")
    }));

    let errors = compose_errors(
        ZENER_BENCH,
        "module Other(a, b) {\n  resistor R1 1k\n  connect R1.p1 to a\n  connect R1.p2 to b\n}\n",
    );
    assert!(
        errors[0]
            .message
            .contains("not defined by the design (the design defines: Other)")
    );
}

#[test]
fn bench_must_declare_and_instantiate_a_dut() {
    let without_dut = ZENER_BENCH.replace("dut Regulator\n", "");
    let errors = compose_errors(&without_dut, HONEST_DESIGN);
    assert!(errors[0].message.contains("top-level `dut <Module>` line"));

    let never_used = "dut Regulator\nnet GND\nsource V1 1V\nresistor R1 1k\nconnect V1.plus to R1.p1\nconnect R1.p2 to GND\nconnect V1.minus to GND\nsimulate op\n";
    let outcome = run(never_used, HONEST_DESIGN);
    assert!(
        outcome
            .report
            .diagnostics
            .iter()
            .any(|d| d.code == "KES-B001" && d.message.contains("never instantiated")),
        "{:?}",
        outcome.report.diagnostics
    );
}

#[test]
fn malformed_dut_lines_fail_closed() {
    for (line, expected) in [
        ("dut", "needs a module name"),
        (
            "dut Regulator forbid teleporter",
            "unknown DUT policy kind `teleporter`",
        ),
        ("dut Regulator source", "write `allow source`"),
        (
            "dut Regulator only resistor only diode",
            "`only` may appear once",
        ),
    ] {
        let bench = ZENER_BENCH.replace("dut Regulator", line);
        let errors = compose_errors(&bench, HONEST_DESIGN);
        assert!(errors[0].message.contains(expected), "{line}: {errors:?}");
        assert_eq!(errors[0].line, Some(2), "{line}");
    }

    let duplicated =
        ZENER_BENCH.replace("dut Regulator", "dut Regulator\ndut Regulator allow source");
    let errors = compose_errors(&duplicated, HONEST_DESIGN);
    assert!(errors[0].message.contains("more than one `dut` line"));

    let nested = format!("module Wrapper(a) {{\ndut Regulator\n}}\n{ZENER_BENCH}");
    let errors = compose_errors(&nested, HONEST_DESIGN);
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("top level of the bench"))
    );
}

#[test]
fn design_errors_point_at_design_lines() {
    let design = "\
// line 1
module Regulator(vin, vout, gnd) {
  resistor RS 470
  diode DZ NOPE_MODEL
  connect RS.p1 to vin
  connect RS.p2 to vout
  connect DZ.p2 to vout
  connect DZ.p1 to gnd
}
";
    let outcome = run(ZENER_BENCH, design);
    let error = outcome
        .report
        .diagnostics
        .iter()
        .find(|d| d.severity == DiagnosticSeverity::Error)
        .expect("unknown model must fail");
    assert!(error.message.starts_with("[design]"), "{error:?}");
    assert_eq!(error.line, Some(4), "{error:?}");
}

#[test]
fn spice_subcircuit_designs_compose_through_the_importer() {
    // The importer renames a port literally called `gnd` (to `port_gnd`), and
    // the port contract reports that clearly; this bench uses `ref` instead.
    let netlist = "\
* Zener regulator delivered as a SPICE subcircuit
.SUBCKT Regulator vin vout ref
RS vin vout 470
DZ ref vout BZX84C5V1
.ENDS Regulator
V1 in 0 DC 12
X1 in out 0 Regulator
RL out 0 1k
.op
.end
";
    let imported = import_spice(netlist);
    let design = imported
        .kess_source
        .clone()
        .unwrap_or_else(|| panic!("import should succeed: {:?}", imported.diagnostics));
    let bench = ZENER_BENCH.replace("U1.gnd", "U1.ref");
    let outcome = run(&bench, &design);
    assert!(
        outcome.violations().is_empty() && !outcome.report.has_errors(),
        "{:?}\n{design}",
        outcome.report.diagnostics
    );
}

#[test]
fn dut_module_embedding_simulate_or_assert_is_rejected_in_bench_and_elaboration() {
    let simulate_cheat = "\
module Regulator(vin, vout, gnd) {
  resistor RS 470
  diode DZ BZX84C5V1
  connect RS.p1 to vin
  connect RS.p2 to vout
  connect DZ.p2 to vout
  connect DZ.p1 to gnd
  simulate tran 10us 1ms
}
";
    let errors = compose_errors(ZENER_BENCH, simulate_cheat);
    assert!(
        errors.iter().any(|e| e.code == "KES-B002"
            && e.message.contains("`simulate`")
            && e.message.contains("Regulator")
            && e.line == Some(8)),
        "{errors:?}"
    );

    let assert_cheat = "\
module Regulator(vin, vout, gnd) {
  resistor RS 470
  diode DZ BZX84C5V1
  connect RS.p1 to vin
  connect RS.p2 to vout
  connect DZ.p2 to vout
  connect DZ.p1 to gnd
  assert value(V(vout)) > 0V
}
";
    let errors = compose_errors(ZENER_BENCH, assert_cheat);
    assert!(
        errors.iter().any(|e| e.code == "KES-B002"
            && e.message.contains("`assert`")
            && e.message.contains("Regulator")
            && e.line == Some(8)),
        "{errors:?}"
    );

    // Even inside a nested helper module used by the DUT, simulate/assert is forbidden.
    let nested_cheat = "\
module Helper(a, b) {
  resistor R1 1k
  connect R1.p1 to a
  connect R1.p2 to b
  simulate op
}
module Regulator(vin, vout, gnd) {
  use Helper H1
  connect H1.a to vin
  connect H1.b to vout
  connect gnd to gnd
}
";
    let errors = compose_errors(ZENER_BENCH, nested_cheat);
    assert!(
        errors
            .iter()
            .any(|e| e.code == "KES-B002" && e.message.contains("Helper")),
        "{errors:?}"
    );

    // Standalone (non-bench) compilation must also reject simulate/assert inside any
    // non-parameterized module body.
    for body_stmt in ["simulate tran 10us 1ms", "assert value(V(OUT)) > 0V"] {
        let standalone = format!(
            "\
module Block(a, b) {{
  resistor R1 1k
  connect R1.p1 to a
  connect R1.p2 to b
  {body_stmt}
}}
net GND
net OUT
source V1 5V
use Block B1
connect V1.plus to OUT
connect V1.minus to GND
connect B1.a to OUT
connect B1.b to GND
simulate op
"
        );
        let report = compile_source(&standalone, CompileOptions::default());
        assert!(report.has_errors(), "{body_stmt}: {:?}", report.diagnostics);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == "KES-C008" && d.message.contains("circuit root")),
            "{body_stmt}: {:?}",
            report.diagnostics
        );
    }
}
