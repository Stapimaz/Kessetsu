//! Datasheet-anchored built-in models: every clean-room part-numbered model must
//! declare clean Apache-2.0 provenance (zero `legacy-provenance`, zero `mfg=`)
//! and stay inside the public datasheet limits it was fitted to, through the
//! normal Kessetsu compilation and Ngspice simulation pipeline.

use kessetsu_core::{
    CompileOptions, compile_source,
    ir::ModelDefinition,
    measurement::evaluate_assertion_metric,
    models::{builtin_model, builtin_model_catalog},
    simulation::{CancellationToken, NgspiceRunner, SimulationRequest, SimulationRunner},
};

fn run_single_metric(source: &str, label: &str) -> Option<Vec<f64>> {
    let runner = NgspiceRunner::discover();
    if !runner.executable().exists() {
        eprintln!("ngspice not available; skipping datasheet anchor {label}");
        return None;
    }
    let report = compile_source(source, CompileOptions::default());
    assert!(!report.has_errors(), "{label}: {:?}", report.diagnostics);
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
    assert!(
        simulation.succeeded(),
        "{label}: errors={:?} stderr={}",
        simulation.errors,
        simulation.raw_log.stderr
    );
    let values = circuit
        .assertions
        .iter()
        .map(|assertion| {
            evaluate_assertion_metric(assertion, &circuit, &simulation)
                .unwrap_or_else(|err| panic!("{label}: {err}"))
        })
        .collect();
    Some(values)
}

/// Runs a fixed-VCE, fixed-IB operating point and returns (IC, VBE) magnitudes.
fn bias_point(model: &str, pnp: bool, base_current: f64, vce: f64) -> Option<(f64, f64)> {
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
    let values = run_single_metric(&source, model)?;
    Some((values[0].abs(), values[1].abs()))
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
    // 2N3904: hFE 100..300 at 10 mA, VCE = 1 V; VBE(sat) <= 0.85 V.
    Anchor {
        model: "2N3904",
        pnp: false,
        vce: 1.0,
        base_current: 45e-6,
        collector_window: (6.0e-3, 14.0e-3),
        beta_window: (100.0, 300.0),
        vbe_max: 0.85,
    },
    // 2N3906: hFE 100..300 at 10 mA, VCE = -1 V; |VBE(sat)| <= 0.85 V.
    Anchor {
        model: "2N3906",
        pnp: true,
        vce: 1.0,
        base_current: 50e-6,
        collector_window: (6.0e-3, 14.0e-3),
        beta_window: (100.0, 300.0),
        vbe_max: 0.85,
    },
    // 2N2222: hFE 100..300 at 150 mA, VCE = 10 V; VBE <= 1.2 V.
    Anchor {
        model: "2N2222",
        pnp: false,
        vce: 10.0,
        base_current: 0.85e-3,
        collector_window: (0.10, 0.20),
        beta_window: (100.0, 300.0),
        vbe_max: 1.2,
    },
    // BC547 (midpoint BC547B): hFE 200..450 at 2 mA, VCE = 5 V; VBE(on) <= 0.70 V.
    Anchor {
        model: "BC547",
        pnp: false,
        vce: 5.0,
        base_current: 5.8e-6,
        collector_window: (1.5e-3, 2.5e-3),
        beta_window: (200.0, 450.0),
        vbe_max: 0.70,
    },
    // BC557 (midpoint BC557B): hFE 220..475 at 2 mA, VCE = -5 V; |VBE(on)| <= 0.75 V.
    Anchor {
        model: "BC557",
        pnp: true,
        vce: 5.0,
        base_current: 6.2e-6,
        collector_window: (1.5e-3, 2.5e-3),
        beta_window: (220.0, 475.0),
        vbe_max: 0.75,
    },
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
fn zero_builtin_models_carry_legacy_provenance_or_vendor_tokens() {
    let catalog = builtin_model_catalog();
    assert!(!catalog.is_empty());
    for model in &catalog {
        assert_eq!(
            model.provenance.license, "Apache-2.0",
            "{} must be Apache-2.0, found {:?}",
            model.name, model.provenance
        );
        assert!(
            !model
                .provenance
                .license
                .to_ascii_lowercase()
                .contains("legacy"),
            "{} carries legacy license: {}",
            model.name,
            model.provenance.license
        );
        assert!(
            !model
                .provenance
                .source
                .to_ascii_lowercase()
                .contains("legacy"),
            "{} carries legacy source: {}",
            model.name,
            model.provenance.source
        );
        let directive = match &model.definition {
            ModelDefinition::Device { directive }
            | ModelDefinition::Subcircuit { directive, .. } => directive.as_str(),
            ModelDefinition::ExternalSubcircuit { .. } => "",
        };
        let lower = directive.to_ascii_lowercase();
        for forbidden in ["mfg=", "vpk=", "iave=", "type=silicon"] {
            assert!(
                !lower.contains(forbidden),
                "{} directive contains vendor-specific token '{forbidden}': {directive}",
                model.name
            );
        }
    }
}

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
    for name in [
        "2N3904", "2N3906", "2N2222", "BC547", "BC557", "BD139", "BD140", "TIP31C", "TIP32C",
        "BC337",
    ] {
        let model = builtin_model(name).unwrap_or_else(|| panic!("{name} is built in"));
        assert_eq!(model.name, name);
        assert_eq!(model.provenance.license, "Apache-2.0");
        assert!(
            model.provenance.source.contains("not a manufacturer model"),
            "{name}: {}",
            model.provenance.source
        );
    }
    for name in ["BD139", "BD140", "TIP31C", "TIP32C", "BC337"] {
        let model = builtin_model(name).unwrap();
        assert_eq!(model.provenance.version, "1.0.0");
    }
}

#[test]
fn small_signal_mosfets_have_realistic_gate_capacitance_threshold_and_rdson() {
    // Verify 2N7000 and BSS84 input capacitance Ciss = Cgs + Cgd is in the
    // realistic 20..60 pF datasheet range (fixing the 10,000x CGSO F/m unit bug
    // that previously produced ~15 fF under default W=100u).
    let freq_hz = 1.0e6;
    let cases = [
        // (model, pmos, vds_bias, vgs_on, id_on, vth_window, rdson_window, ciss_window)
        (
            "2N7000",
            false,
            10.0,
            10.0,
            0.1,
            (0.8, 3.0),
            (0.5, 5.0),
            (20e-12, 60e-12),
        ),
        (
            "BSS84",
            true,
            -10.0,
            -10.0,
            0.1,
            (0.8, 2.0),
            (1.0, 8.0),
            (20e-12, 60e-12),
        ),
    ];

    for (model, pmos, vds_bias, vgs_on, id_on, vth_window, rdson_window, ciss_window) in cases {
        // 1. AC input capacitance Ciss at Vgs = 0 V, Vds = vds_bias, f = 1 MHz.
        // Source is at GND, drain is AC-shorted to GND through VDS, and VG drives the gate.
        let ciss_source = format!(
            "net GND\nnet G\nnet D\nsource VG ac(1V)\nsource VDS {vds_bias}V\nmosfet M1 {model}\n\
             connect VG.plus to G\nconnect VG.minus to GND\n\
             connect VDS.plus to D\nconnect VDS.minus to GND\n\
             connect M1.d to D\nconnect M1.g to G\nconnect M1.s to GND\n\
             simulate ac dec 10 100kHz 10MHz\n\
             assert impedance(V(G), I(VG), 1MHz) > 0\n"
        );
        let Some(values) = run_single_metric(&ciss_source, &format!("{model} Ciss")) else {
            return;
        };
        let z_in = values[0];
        let ciss = 1.0 / (std::f64::consts::TAU * freq_hz * z_in);
        assert!(
            (ciss_window.0..=ciss_window.1).contains(&ciss),
            "{model}: measured Ciss = {:.2} pF (|Zin@1MHz| = {:.1} Ohm) outside {:?} F",
            ciss * 1e12,
            z_in,
            ciss_window
        );

        // 2. Diode-connected threshold Vgs(th) at Id = 250 uA (Vds = Vgs).
        let (isrc_conn, vgs_sign) = if pmos {
            ("connect ITH.plus to D\nconnect ITH.minus to GND", -1.0)
        } else {
            ("connect ITH.plus to GND\nconnect ITH.minus to D", 1.0)
        };
        let vth_source = format!(
            "net GND\nnet D\ncurrent_source ITH 250uA\nmosfet M1 {model}\n\
             {isrc_conn}\nconnect M1.d to D\nconnect M1.g to D\nconnect M1.s to GND\n\
             simulate op\nassert value(V(D)) > -100V\n"
        );
        let values = run_single_metric(&vth_source, &format!("{model} Vgs(th)")).unwrap();
        let vth = values[0] * vgs_sign;
        assert!(
            (vth_window.0..=vth_window.1).contains(&vth),
            "{model}: measured |Vgs(th)| = {vth:.3} V outside {:?}",
            vth_window
        );

        // 3. On-resistance Rds(on) at Vgs = vgs_on, Id = id_on.
        let id_conn = if pmos {
            "connect ID.plus to D\nconnect ID.minus to GND"
        } else {
            "connect ID.plus to GND\nconnect ID.minus to D"
        };
        let rdson_source = format!(
            "net GND\nnet G\nnet D\nsource VG {vgs_on}V\ncurrent_source ID {id_on}A\nmosfet M1 {model}\n\
             connect VG.plus to G\nconnect VG.minus to GND\n\
             {id_conn}\nconnect M1.d to D\nconnect M1.g to G\nconnect M1.s to GND\n\
             simulate op\nassert value(V(D)) > -100V\n"
        );
        let values = run_single_metric(&rdson_source, &format!("{model} Rds(on)")).unwrap();
        let rdson = values[0].abs() / id_on;
        assert!(
            (rdson_window.0..=rdson_window.1).contains(&rdson),
            "{model}: measured Rds(on) = {rdson:.3} Ohm outside {:?}",
            rdson_window
        );
    }
}

#[test]
fn power_vdmos_models_match_datasheet_vth_rdson_and_ciss_anchors() {
    let freq_hz = 1.0e5; // 100 kHz so Rg (~2.5-3 Ohm) is tiny compared to Xc (~1 kOhm)
    let cases = [
        // IRF540: Vgs(th) 2..4 V, Rds(on) <= 77 mOhm @ Vgs=10V, Ciss ~1.2..2.5 nF
        (
            "IRF540",
            false,
            25.0,
            10.0,
            10.0,
            (2.0, 4.0),
            (0.025, 0.077),
            (1.0e-9, 3.0e-9),
        ),
        // IRF9540: |Vgs(th)| 2..4 V, Rds(on) <= 200 mOhm @ Vgs=-10V, Ciss ~0.8..2.2 nF
        (
            "IRF9540",
            true,
            -25.0,
            -10.0,
            5.0,
            (2.0, 4.0),
            (0.080, 0.200),
            (0.8e-9, 2.5e-9),
        ),
    ];

    for (model, pmos, vds_bias, vgs_on, id_on, vth_window, rdson_window, ciss_window) in cases {
        let ciss_source = format!(
            "net GND\nnet G\nnet D\nsource VG ac(1V)\nsource VDS {vds_bias}V\nmosfet M1 {model}\n\
             connect VG.plus to G\nconnect VG.minus to GND\n\
             connect VDS.plus to D\nconnect VDS.minus to GND\n\
             connect M1.d to D\nconnect M1.g to G\nconnect M1.s to GND\n\
             simulate ac dec 10 10kHz 1MHz\n\
             assert impedance(V(G), I(VG), 100kHz) > 0\n"
        );
        let Some(values) = run_single_metric(&ciss_source, &format!("{model} Ciss")) else {
            return;
        };
        let z_in = values[0];
        let ciss = 1.0 / (std::f64::consts::TAU * freq_hz * z_in);
        assert!(
            (ciss_window.0..=ciss_window.1).contains(&ciss),
            "{model}: measured Ciss = {:.2} nF outside {:?} F",
            ciss * 1e9,
            ciss_window
        );

        let (isrc_conn, vgs_sign) = if pmos {
            ("connect ITH.plus to D\nconnect ITH.minus to GND", -1.0)
        } else {
            ("connect ITH.plus to GND\nconnect ITH.minus to D", 1.0)
        };
        let vth_source = format!(
            "net GND\nnet D\ncurrent_source ITH 250uA\nmosfet M1 {model}\n\
             {isrc_conn}\nconnect M1.d to D\nconnect M1.g to D\nconnect M1.s to GND\n\
             simulate op\nassert value(V(D)) > -100V\n"
        );
        let values = run_single_metric(&vth_source, &format!("{model} Vgs(th)")).unwrap();
        let vth = values[0] * vgs_sign;
        assert!(
            (vth_window.0..=vth_window.1).contains(&vth),
            "{model}: measured |Vgs(th)| = {vth:.3} V outside {:?}",
            vth_window
        );

        let id_conn = if pmos {
            "connect ID.plus to D\nconnect ID.minus to GND"
        } else {
            "connect ID.plus to GND\nconnect ID.minus to D"
        };
        let rdson_source = format!(
            "net GND\nnet G\nnet D\nsource VG {vgs_on}V\ncurrent_source ID {id_on}A\nmosfet M1 {model}\n\
             connect VG.plus to G\nconnect VG.minus to GND\n\
             {id_conn}\nconnect M1.d to D\nconnect M1.g to G\nconnect M1.s to GND\n\
             simulate op\nassert value(V(D)) > -100V\n"
        );
        let values = run_single_metric(&rdson_source, &format!("{model} Rds(on)")).unwrap();
        let rdson = values[0].abs() / id_on;
        assert!(
            (rdson_window.0..=rdson_window.1).contains(&rdson),
            "{model}: measured Rds(on) = {:.1} mOhm outside {:?} Ohm",
            rdson * 1e3,
            rdson_window
        );
    }
}

#[test]
fn clean_room_diodes_leds_zeners_and_jfets_match_datasheet_anchors() {
    // Diodes & LEDs forward drop at datasheet test currents.
    let diode_cases = [
        ("1N4148", 10e-3, (0.60, 0.90)),
        ("1N4007", 1.0, (0.80, 1.10)),
        ("1N5819", 1.0, (0.30, 0.60)),
        ("LED_RED", 20e-3, (1.70, 2.20)),
        ("LED_GREEN", 20e-3, (1.90, 2.50)),
        ("LED_BLUE", 20e-3, (2.80, 3.60)),
        ("LED_WHITE", 20e-3, (2.90, 3.70)),
    ];
    for (model, current, vf_window) in diode_cases {
        let source = format!(
            "net GND\nnet A\ncurrent_source IF {current}A\ndiode D1 {model}\n\
             connect IF.plus to GND\nconnect IF.minus to A\n\
             connect D1.anode to A\nconnect D1.cathode to GND\n\
             simulate op\nassert value(V(A)) > -10V\n"
        );
        let Some(values) = run_single_metric(&source, model) else {
            return;
        };
        let vf = values[0];
        assert!(
            (vf_window.0..=vf_window.1).contains(&vf),
            "{model}: VF = {vf:.3} V @ {current} A outside {:?}",
            vf_window
        );
    }

    // Zener dynamic impedance r_z = (Vz(15mA) - Vz(5mA)) / 10mA is realistic (> 4 Ohm).
    for (model, v_window, rz_min) in [
        ("1N4733A", (4.95, 5.25), 4.0),
        ("BZX84C3V3", (3.20, 3.45), 5.0),
        ("BZX84C5V1", (5.00, 5.30), 8.0),
        ("BZX84C12", (11.80, 12.25), 8.0),
    ] {
        let source = format!(
            "net GND\nnet K1\nnet K2\ncurrent_source I1 5mA\ncurrent_source I2 15mA\n\
             diode D1 {model}\ndiode D2 {model}\n\
             connect I1.plus to GND\nconnect I1.minus to K1\n\
             connect I2.plus to GND\nconnect I2.minus to K2\n\
             connect D1.cathode to K1\nconnect D1.anode to GND\n\
             connect D2.cathode to K2\nconnect D2.anode to GND\n\
             simulate op\nassert value(V(K1)) > 0V\nassert value(V(K2)) > 0V\n"
        );
        let values = run_single_metric(&source, model).unwrap();
        let v_5m = values[0];
        let v_15m = values[1];
        let rz = (v_15m - v_5m) / 10e-3;
        assert!(
            (v_window.0..=v_window.1).contains(&v_5m),
            "{model}: Vz(5mA) = {v_5m:.3} V outside {:?}",
            v_window
        );
        assert!(
            rz >= rz_min,
            "{model}: dynamic impedance r_z = {rz:.2} Ohm below realistic floor {rz_min} Ohm"
        );
    }

    // JFET IDSS at Vgs = 0 V, |Vds| = 15 V.
    for (model, pjf, idss_window) in [
        ("2N5457", false, (1.0e-3, 5.0e-3)),
        ("J2N5457", false, (1.0e-3, 5.0e-3)),
        ("2N5460", true, (1.0e-3, 5.0e-3)),
        ("J201", false, (0.2e-3, 1.0e-3)),
    ] {
        let vds_conn = if pjf {
            "connect VDS.plus to GND\nconnect VDS.minus to D"
        } else {
            "connect VDS.plus to D\nconnect VDS.minus to GND"
        };
        let source = format!(
            "net GND\nnet D\nsource VDS 15V\njfet J1 {model}\n\
             {vds_conn}\nconnect J1.d to D\nconnect J1.g to GND\nconnect J1.s to GND\n\
             simulate op\nassert value(I(VDS)) > -1A\n"
        );
        let values = run_single_metric(&source, model).unwrap();
        let idss = values[0].abs();
        assert!(
            (idss_window.0..=idss_window.1).contains(&idss),
            "{model}: IDSS = {:.3} mA outside {:?} A",
            idss * 1e3,
            idss_window
        );
    }
}
