//! The four-stage discrete amplifier assignment: the evaluator bench must
//! accept the reference design, and reject designs that pass by changing
//! the test instead of the circuit.

use kessetsu_core::{
    CompileOptions,
    bench::compose_bench,
    compile_source,
    report::{ReportContext, markdown_report},
    sim_result::{AssertionStatus, evaluate_assertions},
    simulation::{CancellationToken, NgspiceRunner, SimulationRequest, SimulationRunner},
};

fn example(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/assignment-amplifier")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn reference_design_passes_every_bench_requirement() {
    let bench = example("bench.kess");
    let design = example("reference_design.kess");
    let composition = compose_bench(&bench, &design).expect("bench composes");
    let report = compile_source(&composition.source, CompileOptions::default());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let circuit = report.ir.as_ref().expect("typed IR");
    assert!(composition.check_policies(circuit).is_empty());
    assert_eq!(circuit.assertions.len(), 11);

    let runner = NgspiceRunner::discover();
    if !runner.executable().exists() {
        eprintln!("ngspice not available; skipping flagship simulation");
        return;
    }
    let simulation = runner
        .run(
            &SimulationRequest::new(
                report.spice_netlist.clone().expect("netlist"),
                circuit.analyses.clone(),
            ),
            &CancellationToken::new(),
        )
        .expect("ngspice launches");
    assert!(simulation.succeeded(), "{:?}", simulation.errors);
    let assertions = evaluate_assertions(circuit, &simulation);
    let failing: Vec<_> = assertions
        .assertions
        .iter()
        .filter(|result| result.status != AssertionStatus::Pass)
        .map(|result| {
            format!(
                "{} {}({}) actual {:?}",
                result.code, result.metric, result.signal, result.actual
            )
        })
        .collect();
    assert!(failing.is_empty(), "{failing:#?}");
    assert_eq!(assertions.summary.passed, 11);

    let markdown = markdown_report(
        &ReportContext {
            design: "reference_design.kess",
            design_sha256: &composition.design_sha256,
            requirement_authority: "bench `bench.kess`",
            simulator_version: &simulation.simulator.version,
            kessetsu_version: "test",
        },
        circuit,
        &assertions,
    );
    assert!(
        markdown.contains("**Result:** 11 of 11 checks passed"),
        "{markdown}"
    );
    assert!(markdown.contains("| KES-T005 | `output_power(V(OUT),RL,10ms,20ms)` | >= 2 W |"));
    assert!(markdown.contains("| `TIP31C` | Kessetsu datasheet-anchored approximation"));
    assert!(markdown.contains("## Scope"));
}

#[test]
fn op_amp_shortcut_is_rejected_by_the_discrete_only_policy() {
    let bench = example("bench.kess");
    let design = "\
module Amplifier(in, out, vcc, vee, gnd) {
  net FB
  opamp U1 KESSETSU_OPAMP_V2
  resistor RF 1Meg
  resistor RG 1k
  capacitor CIN 10u
  net X
  connect CIN.p1 to in
  connect CIN.p2 to X
  connect U1.in_p to X
  connect U1.in_n to FB
  connect U1.out to out
  connect U1.vcc to vcc
  connect U1.vee to vee
  connect RF.p1 to out
  connect RF.p2 to FB
  connect RG.p1 to FB
  connect RG.p2 to gnd
}
";
    let composition = compose_bench(&bench, design).expect("bench composes");
    let report = compile_source(&composition.source, CompileOptions::default());
    let circuit = report.ir.as_ref().expect("typed IR");
    let violations = composition.check_policies(circuit);
    assert!(
        violations
            .iter()
            .any(|v| v.message.contains("is an `opamp` inside DUT instance U1")),
        "{violations:?}"
    );
}

#[test]
fn agent_designs_still_pass_the_unchanged_bench() {
    let runner = NgspiceRunner::discover();
    if !runner.executable().exists() {
        eprintln!("ngspice not available; skipping agent design regression");
        return;
    }
    let bench = example("bench.kess");
    for file in [
        "agent-designs/claude-opus-5.5.kess",
        "agent-designs/gemini-4-neon.kess",
    ] {
        let composition = compose_bench(&bench, &example(file)).expect("bench composes");
        let report = compile_source(&composition.source, CompileOptions::default());
        assert!(!report.has_errors(), "{file}: {:?}", report.diagnostics);
        let circuit = report.ir.as_ref().expect("typed IR");
        assert!(composition.check_policies(circuit).is_empty(), "{file}");
        let simulation = runner
            .run(
                &SimulationRequest::new(
                    report.spice_netlist.clone().expect("netlist"),
                    circuit.analyses.clone(),
                ),
                &CancellationToken::new(),
            )
            .expect("ngspice launches");
        assert!(simulation.succeeded(), "{file}: {:?}", simulation.errors);
        let assertions = evaluate_assertions(circuit, &simulation);
        assert_eq!(
            assertions.summary.passed, 11,
            "{file}: {:?}",
            assertions.assertions
        );
    }
}
