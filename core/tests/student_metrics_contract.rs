//! Metrics a typical amplifier assignment's performance table needs:
//! input/output impedance and supply power, checked against hand analysis.

use kessetsu_core::{
    CompileOptions, compile_source,
    compiler::DiagnosticSeverity,
    measurement::evaluate_assertion_metric,
    simulation::{CancellationToken, NgspiceRunner, SimulationRequest, SimulationRunner},
};

fn measure(source: &str) -> Option<Vec<(String, f64)>> {
    let runner = NgspiceRunner::discover();
    if !runner.executable().exists() {
        eprintln!("ngspice not available; skipping simulated metric checks");
        return None;
    }
    let report = compile_source(source, CompileOptions::default());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let circuit = report.ir.expect("typed IR");
    let netlist = report.spice_netlist.expect("netlist");
    let simulation = runner
        .run(
            &SimulationRequest::new(netlist, circuit.analyses.clone()),
            &CancellationToken::new(),
        )
        .expect("ngspice launches");
    assert!(simulation.succeeded(), "{:?}", simulation.errors);
    Some(
        circuit
            .assertions
            .iter()
            .map(|assertion| {
                let value = evaluate_assertion_metric(assertion, &circuit, &simulation)
                    .unwrap_or_else(|error| panic!("{}: {error}", assertion.signal));
                (format!("{}({})", assertion.metric, assertion.signal), value)
            })
            .collect(),
    )
}

fn assert_close(actual: f64, expected: f64, relative: f64, label: &str) {
    assert!(
        ((actual - expected) / expected).abs() <= relative,
        "{label}: expected {expected}, got {actual}"
    );
}

#[test]
fn impedance_matches_hand_analysis_for_input_and_output_ports() {
    // Input: RS = 1k in series, R1 = 10k to ground -> Zin at IN = 10k.
    // Output: test source through 1 F into RO = 2k -> Zout = 2k at 1 kHz.
    let Some(values) = measure(
        "\
net GND
net SRC
net IN
net OUT
net T
source VS ac(1V)
resistor RS 1k
resistor R1 10k
connect VS.plus to SRC
connect VS.minus to GND
connect RS.p1 to SRC
connect RS.p2 to IN
connect R1.p1 to IN
connect R1.p2 to GND
source VT ac(1V)
capacitor CT 1
resistor RO 2k
connect VT.plus to T
connect VT.minus to GND
connect CT.p1 to T
connect CT.p2 to OUT
connect RO.p1 to OUT
connect RO.p2 to GND
simulate ac dec 10 100Hz 10kHz
assert impedance(V(IN), I(VS), 1kHz) > 0
assert impedance(V(OUT), I(VT), 1kHz) > 0
assert impedance(V(SRC, IN), I(VS), 1kHz) > 0
",
    ) else {
        return;
    };
    assert_close(values[0].1, 10_000.0, 1e-6, &values[0].0);
    assert_close(values[1].1, 2_000.0, 1e-6, &values[1].0);
    // Differential voltage across RS over its current is RS itself.
    assert_close(values[2].1, 1_000.0, 1e-6, &values[2].0);
}

#[test]
fn supply_power_matches_hand_analysis_at_op_and_in_transient() {
    // +10 V and -10 V rails each drive 1 kOhm: 100 mW per rail.
    let Some(values) = measure(
        "\
net GND
net VCC
net VEE
source VP 10V
source VN 10V
resistor RA 1k
resistor RB 1k
connect VP.plus to VCC
connect VP.minus to GND
connect VN.plus to GND
connect VN.minus to VEE
connect RA.p1 to VCC
connect RA.p2 to GND
connect RB.p1 to GND
connect RB.p2 to VEE
simulate op
assert supply_power(V(VCC), I(VP)) > 0
assert supply_power(V(VCC), I(VP), V(VEE), I(VN)) > 0
",
    ) else {
        return;
    };
    assert_close(values[0].1, 0.1, 1e-9, &values[0].0);
    assert_close(values[1].1, 0.2, 1e-9, &values[1].0);

    // A 10 V, 1 kHz sine into 1 kOhm delivers 50 mW on average.
    let Some(values) = measure(
        "\
net GND
net A
source VP sine(0V, 10V, 1kHz)
resistor RA 1k
connect VP.plus to A
connect VP.minus to GND
connect RA.p1 to A
connect RA.p2 to GND
simulate tran 1us 4ms
assert supply_power(V(A), I(VP), 2ms, 4ms) > 0
",
    ) else {
        return;
    };
    assert_close(values[0].1, 0.05, 1e-3, &values[0].0);
}

#[test]
fn malformed_impedance_and_supply_power_fail_semantic_validation() {
    for assertion in [
        "assert impedance(V(OUT), V(IN), 1kHz) > 1k",
        "assert impedance(V(OUT), I(VS)) > 1k",
        "assert impedance(V(OUT), I(VS), 0Hz) > 1k",
        "assert supply_power(V(OUT)) < 1W",
        "assert supply_power(I(VS), V(OUT)) < 1W",
    ] {
        let source = format!(
            "net GND\nnet OUT\nsource VS ac(1V)\nresistor R1 1k\nconnect VS.plus to OUT\nconnect VS.minus to GND\nconnect R1.p1 to OUT\nconnect R1.p2 to GND\nsimulate ac dec 10 100Hz 10kHz\n{assertion}\n"
        );
        let report = compile_source(&source, CompileOptions::default());
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == "KES-C006" && d.severity == DiagnosticSeverity::Error),
            "{assertion}: {:?}",
            report.diagnostics
        );
    }
}
