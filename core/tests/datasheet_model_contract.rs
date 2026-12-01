//! Datasheet-anchored built-in BJTs: each model must stay inside the public
//! datasheet limits it was fitted to, through the normal Kessetsu pipeline.

use kessetsu_core::{
    CompileOptions, compile_source,
    measurement::evaluate_assertion_metric,
    models::builtin_model,
    simulation::{CancellationToken, NgspiceRunner, SimulationRequest, SimulationRunner},
};

/// Runs a fixed-VCE, fixed-IB operating point and returns (IC, VBE) magnitudes.
fn bias_point(model: &str, pnp: bool, base_current: f64, vce: f64) -> Option<(f64, f64)> {
    let runner = NgspiceRunner::discover();
    if !runner.executable().exists() {
        eprintln!("ngspice not available; skipping datasheet anchors");
        return None;
    }
    let polarity = if pnp { "pnp" } else { "npn" };
    // PNP: source plus to ground so the collector sits at -VCE; the current
    // source pulls base current out of the base instead of pushing it in.
    let (collector, base) = if pnp {
        (
            "connect VC.plus to GND\nconnect VC.minus to C",
            "connect IB.plus to B\nconnect IB.minus to GND",
        )
    } else {
        (
            "connect VC.plus to C\nconnect VC.minus to GND",
            "connect IB.plus to GND\nconnect IB.minus to B",
        )
    };
    let source = format!(
        "net GND\nnet C\nnet B\nsource VC {vce}V\ncurrent_source IB {base_current}A\ntransistor Q1 {polarity} {model}\n{collector}\n{base}\nconnect Q1.c to C\nconnect Q1.b to B\nconnect Q1.e to GND\nsimulate op\nassert value(I(VC)) > -1000A\nassert value(V(B)) > -1000V\n"
    );
    let report = compile_source(&source, CompileOptions::default());
    assert!(!report.has_errors(), "{model}: {:?}", report.diagnostics);
    let circuit = report.ir.expect("typed IR");
    let simulation = runner
        .run(
            &SimulationRequest::new(
                report.spice_netlist.expect("netlist"),
                circuit.analyses.clone(),
            ),
            &CancellationToken::new(),
        )
        .expect("ngspice launches");
    assert!(simulation.succeeded(), "{model}: {:?}", simulation.errors);
    let ic = evaluate_assertion_metric(&circuit.assertions[0], &circuit, &simulation).unwrap();
    let vb = evaluate_assertion_metric(&circuit.assertions[1], &circuit, &simulation).unwrap();
    Some((ic.abs(), vb.abs()))
}

struct Anchor {
    model: &'static str,
    pnp: bool,
    vce: f64,
    /// Base current that lands near the datasheet test current.
    base_current: f64,
    collector_window: (f64, f64),
    beta_window: (f64, f64),
    vbe_max: f64,
}

const ANCHORS: &[Anchor] = &[
    // BD139/BD140: hFE 40..250 at 150 mA, VCE = 2 V.
    Anchor {
        model: "BD139",
        pnp: false,
        vce: 2.0,
        base_current: 1.2e-3,
        collector_window: (0.10, 0.20),
        beta_window: (40.0, 250.0),
        vbe_max: 1.0,
    },
    Anchor {
        model: "BD140",
        pnp: true,
        vce: 2.0,
        base_current: 1.2e-3,
        collector_window: (0.10, 0.20),
        beta_window: (40.0, 250.0),
        vbe_max: 1.0,
    },
    // TIP31C/TIP32C: hFE 10..50 at 3 A, VBE(on) <= 1.8 V, VCE = 4 V.
    Anchor {
        model: "TIP31C",
        pnp: false,
        vce: 4.0,
        base_current: 0.11,
        collector_window: (2.5, 3.5),
        beta_window: (10.0, 50.0),
        vbe_max: 1.8,
    },
    Anchor {
        model: "TIP32C",
        pnp: true,
        vce: 4.0,
        base_current: 0.11,
        collector_window: (2.5, 3.5),
        beta_window: (10.0, 50.0),
        vbe_max: 1.8,
    },
    // BC337: hFE 100..630 at 100 mA, VCE = 1 V.
    Anchor {
        model: "BC337",
        pnp: false,
        vce: 1.0,
        base_current: 0.43e-3,
        collector_window: (0.07, 0.13),
        beta_window: (100.0, 630.0),
        vbe_max: 1.2,
    },
];

#[test]
fn datasheet_anchored_bjts_stay_inside_their_datasheet_limits() {
    for anchor in ANCHORS {
        let Some((ic, vbe)) = bias_point(anchor.model, anchor.pnp, anchor.base_current, anchor.vce)
        else {
            return;
        };
        let beta = ic / anchor.base_current;
        assert!(
            (anchor.collector_window.0..=anchor.collector_window.1).contains(&ic),
            "{}: IC {ic} A outside the anchor window {:?}",
            anchor.model,
            anchor.collector_window
        );
        assert!(
            (anchor.beta_window.0..=anchor.beta_window.1).contains(&beta),
            "{}: beta {beta} outside datasheet hFE {:?}",
            anchor.model,
            anchor.beta_window
        );
        assert!(
            vbe <= anchor.vbe_max,
            "{}: VBE {vbe} V above {} V",
            anchor.model,
            anchor.vbe_max
        );
    }
}

#[test]
fn datasheet_anchored_bjts_declare_honest_provenance() {
    for name in ["BD139", "BD140", "TIP31C", "TIP32C", "BC337"] {
        let model = builtin_model(name).unwrap_or_else(|| panic!("{name} is built in"));
        assert_eq!(model.name, name);
        assert!(
            model.provenance.source.contains("not a manufacturer model"),
            "{name}: {}",
            model.provenance.source
        );
        assert_eq!(model.provenance.version, "1.0.0");
    }
}
