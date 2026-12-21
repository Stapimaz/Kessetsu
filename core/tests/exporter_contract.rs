use kessetsu_core::compiler::{CompileOptions, compile_source};
use kessetsu_core::exporter::{
    EXPORT_SCHEMA_VERSION, ExportFormat, ExportOptions, RenderBackground, export_capabilities,
    export_report,
};

fn compile_fixture() -> kessetsu_core::compiler::CompileReport {
    let source = include_str!("fixtures/benchmarks/rc_filter.kess");
    let report = compile_source(source, CompileOptions::all_outputs());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    report
}

#[test]
fn advertised_formats_are_versioned_deterministic_and_connectivity_safe() {
    let report = compile_fixture();
    let capabilities = export_capabilities();
    assert_eq!(capabilities.len(), 9);
    for descriptor in capabilities {
        assert_eq!(descriptor.schema_version, EXPORT_SCHEMA_VERSION);
        let first = export_report(&report, descriptor.format, ExportOptions::default()).unwrap();
        let second = export_report(&report, descriptor.format, ExportOptions::default()).unwrap();
        assert_eq!(first.bytes, second.bytes, "{:?}", descriptor.format);
        assert_eq!(first.sha256, second.sha256, "{:?}", descriptor.format);
        assert_eq!(first.byte_length, first.bytes.len());
        assert_eq!(first.schema_version, EXPORT_SCHEMA_VERSION);
        assert!(first.connectivity_verified);
        assert_eq!(first.capability, descriptor.capability);
    }
}

#[test]
fn visual_and_eda_payloads_have_real_format_signatures() {
    let report = compile_fixture();
    let export = |format| export_report(&report, format, ExportOptions::default()).unwrap();
    assert!(export(ExportFormat::Svg).bytes.starts_with(b"<svg"));
    assert_eq!(&export(ExportFormat::Png).bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert!(export(ExportFormat::Pdf).bytes.starts_with(b"%PDF-"));
    assert!(export(ExportFormat::Kicad).bytes.starts_with(b"(kicad_sch"));
    assert!(
        export(ExportFormat::Ltspice)
            .bytes
            .starts_with(b"Version 4\nSHEET")
    );
    let json: serde_json::Value =
        serde_json::from_slice(&export(ExportFormat::SchematicJson).bytes).unwrap();
    assert_eq!(json["schema_version"], "kessetsu.schematic.v3");
}

#[test]
fn bom_handoff_and_kicad_share_explicit_physical_part_data() {
    let source = "net GND\nnet IN\nnet OUT\nsource VIN 1V\nresistor R1 10k\nresistor R2 10k\ncapacitor C1 100nF\npart R1 manufacturer=\"Yageo\" mpn=\"RC0603FR-0710KL\" footprint=\"Resistor_SMD:R_0603_1608Metric\" pin_map=\"p1:2,p2:1\" average_dissipation_limit=\"0.1W\" average_dissipation_conditions=\"70 C ambient; no forced airflow\" rating_source=\"User-supplied manufacturer record\"\npart R2 manufacturer=\"Yageo\" mpn=\"RC0603FR-0710KL\" footprint=\"Resistor_SMD:R_0603_1608Metric\" pin_map=\"p1:2,p2:1\"\npart C1 footprint=\"Capacitor_SMD:C_0603_1608Metric\"\nconnect VIN.minus,C1.p2 to GND\nconnect VIN.plus,R1.p1 to IN\nconnect R1.p2,R2.p1 to OUT\nconnect R2.p2,C1.p1 to GND\n";
    let report = compile_source(source, CompileOptions::all_outputs());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let bom = export_report(&report, ExportFormat::BomCsv, ExportOptions::default()).unwrap();
    let bom = String::from_utf8(bom.bytes).unwrap();
    assert!(bom.contains("\"1\",\"R1\""), "{bom}");
    assert!(bom.contains("\"1\",\"R2\""), "{bom}");
    assert!(
        !bom.contains("R1;R2"),
        "parts with different supplied rating evidence must remain separate BOM rows"
    );
    assert!(bom.contains("\"selected\",\"ready\""), "{bom}");
    assert!(bom.contains("\"C1\""), "{bom}");
    assert!(bom.contains("\"incomplete\",\"pin_map_missing\""), "{bom}");
    assert!(bom.contains("average_dissipation<=100.000000mW"), "{bom}");
    assert!(bom.contains("70 C ambient; no forced airflow"), "{bom}");
    assert!(
        !bom.contains("VIN"),
        "abstract sources must not become BOM lines"
    );

    let handoff =
        export_report(&report, ExportFormat::HandoffJson, ExportOptions::default()).unwrap();
    let handoff: serde_json::Value = serde_json::from_slice(&handoff.bytes).unwrap();
    assert_eq!(handoff["schema_version"], "kessetsu.handoff.v2");
    assert_eq!(handoff["counts"]["electrical_components"], 3);
    assert_eq!(handoff["counts"]["assigned_parts"], 3);
    assert_eq!(handoff["counts"]["eda_ready_footprints"], 2);
    assert_eq!(handoff["counts"]["provided_part_ratings"], 1);
    assert_eq!(handoff["footprints"][0]["component"], "C1");
    assert_eq!(handoff["footprints"][0]["eda_ready"], false);

    let kicad = export_report(&report, ExportFormat::Kicad, ExportOptions::default()).unwrap();
    assert!(
        kicad.losses.iter().any(|loss| loss.contains("C1")),
        "{:?}",
        kicad.losses
    );
    let kicad = String::from_utf8(kicad.bytes).unwrap();
    assert!(kicad.contains("\"Footprint\" \"Resistor_SMD:R_0603_1608Metric\""));
    assert!(!kicad.contains("\"Footprint\" \"Capacitor_SMD:C_0603_1608Metric\""));
    assert!(kicad.contains("\"Kessetsu_Pin_Map\" \"p1:2;p2:1\""));
    assert!(kicad.contains("\"Kessetsu_Ratings\" \"average_dissipation<=100.000000mW\""));
    assert!(kicad.contains("(name \"p1\"") && kicad.contains("(number \"2\""));
}

#[test]
fn png_options_are_explicit_and_invalid_scale_fails_closed() {
    let report = compile_fixture();
    let white = export_report(
        &report,
        ExportFormat::Png,
        ExportOptions {
            scale: 1.0,
            background: RenderBackground::White,
        },
    )
    .unwrap();
    let transparent = export_report(
        &report,
        ExportFormat::Png,
        ExportOptions {
            scale: 1.0,
            background: RenderBackground::Transparent,
        },
    )
    .unwrap();
    assert_ne!(white.sha256, transparent.sha256);

    let error = export_report(
        &report,
        ExportFormat::Png,
        ExportOptions {
            scale: 100.0,
            background: RenderBackground::White,
        },
    )
    .unwrap_err();
    assert_eq!(error.code, "KES-X004");
}

#[test]
fn editable_exports_cover_the_complete_canonical_benchmark_corpus() {
    for (name, source) in [
        ("rc", include_str!("fixtures/benchmarks/rc_filter.kess")),
        ("gain", include_str!("fixtures/benchmarks/gain_stage.kess")),
        (
            "power",
            include_str!("fixtures/benchmarks/power_amplifier.kess"),
        ),
        (
            "dense_bias_network",
            include_str!("fixtures/schematic/dense_bias_network.kess"),
        ),
    ] {
        let report = compile_source(source, CompileOptions::all_outputs());
        assert!(!report.has_errors(), "{name}: {:?}", report.diagnostics);
        let schematic = report.schematic.as_ref().unwrap();
        for format in [ExportFormat::Kicad, ExportFormat::Ltspice] {
            let artifact = export_report(&report, format, ExportOptions::default()).unwrap();
            assert!(artifact.connectivity_verified, "{name} {format:?}");
            let text = String::from_utf8(artifact.bytes).unwrap();
            for component in &schematic.components {
                assert!(
                    text.contains(&component.reference),
                    "{name} {format:?} lost {}",
                    component.reference
                );
            }
        }
    }
}

#[test]
fn kicad_keeps_suppressed_generic_models_as_hidden_editable_values() {
    let report = compile_source(
        include_str!("fixtures/benchmarks/gain_stage.kess"),
        CompileOptions::all_outputs(),
    );
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let artifact = export_report(&report, ExportFormat::Kicad, ExportOptions::default()).unwrap();
    let text = String::from_utf8(artifact.bytes).unwrap();
    let generic_value = text
        .lines()
        .find(|line| line.contains("(property \"Value\" \"KESSETSU_OPAMP_V1\""))
        .expect("generic model remains editable in Value");
    assert!(generic_value.contains("(hide yes)"));
    let explicit_value = text
        .lines()
        .find(|line| line.contains("(property \"Value\" \"10 kΩ\""))
        .expect("explicit component value remains available");
    assert!(!explicit_value.contains("(hide yes)"));
}

#[test]
fn unsupported_symbol_and_unverified_connectivity_fail_closed() {
    let mut report = compile_fixture();
    report.schematic.as_mut().unwrap().components[0].symbol =
        kessetsu_core::component::CatalogSymbol::ModulePort;
    let unsupported =
        export_report(&report, ExportFormat::Ltspice, ExportOptions::default()).unwrap_err();
    assert_eq!(unsupported.code, "KES-X013");

    let mut report = compile_fixture();
    report.schematic.as_mut().unwrap().connectivity.verified = false;
    let unverified =
        export_report(&report, ExportFormat::Kicad, ExportOptions::default()).unwrap_err();
    assert_eq!(unverified.code, "KES-X003");
}

#[test]
fn ltspice_analysis_text_uses_dot_directives() {
    for source in [
        include_str!("fixtures/benchmarks/rc_filter.kess"),
        include_str!("fixtures/benchmarks/power_amplifier.kess"),
    ] {
        let report = compile_source(source, CompileOptions::all_outputs());
        let artifact =
            export_report(&report, ExportFormat::Ltspice, ExportOptions::default()).unwrap();
        let text = String::from_utf8(artifact.bytes).unwrap();
        assert!(text.contains("!.ac dec "));
        assert!(!text.contains("!ac "));
        assert!(!text.contains("!tran "));
        if source.contains("simulate tran") {
            assert!(text.contains(";.tran "));
            assert!(
                artifact
                    .warnings
                    .iter()
                    .any(|warning| warning.contains("one active analysis"))
            );
        }
    }
}

#[test]
fn stale_verified_flag_cannot_export_broken_geometry() {
    let mut report = compile_fixture();
    let schematic = report.schematic.as_mut().unwrap();
    schematic.wires[0].points[0].x += 1;
    assert!(schematic.connectivity.verified);
    for format in [
        ExportFormat::Svg,
        ExportFormat::Png,
        ExportFormat::SchematicJson,
        ExportFormat::Kicad,
        ExportFormat::Ltspice,
    ] {
        assert_eq!(
            export_report(&report, format, ExportOptions::default())
                .unwrap_err()
                .code,
            "KES-X003"
        );
    }
    // Independent circuit semantics still export correctly without a drawing.
    assert!(export_report(&report, ExportFormat::Spice, ExportOptions::default()).is_ok());
}

#[test]
fn ltspice_dc_sweep_targets_the_exported_source_name() {
    for (name, expected) in [("VIN", "VIN"), ("bias", "V_bias")] {
        let source = format!(
            "net GND\nnet OUT\nsource {name} 1V\nresistor R1 1k\nconnect {name}.minus,R1.p2 to GND\nconnect {name}.plus,R1.p1 to OUT\nsimulate dc {name} 0V 5V 1V\n"
        );
        let report = compile_source(&source, CompileOptions::all_outputs());
        let artifact =
            export_report(&report, ExportFormat::Ltspice, ExportOptions::default()).unwrap();
        let text = String::from_utf8(artifact.bytes).unwrap();
        assert!(text.contains(&format!("!.dc {expected} 0 5 1")));
        assert!(text.contains(&format!("SYMATTR InstName {expected}\n")));
    }
}

fn apply_ltspice_transform(tf: &str, mut x: i32, mut y: i32) -> (i32, i32) {
    let mirrored = tf.starts_with('M');
    let deg: i32 = tf[1..].parse().unwrap();
    if mirrored {
        x = -x;
    }
    for _ in 0..(deg / 90) {
        (x, y) = (-y, x);
    }
    (x, y)
}

#[test]
fn ltspice_switch_and_dependent_source_pin_coordinates_match_native_symbols() {
    let source = "\
net GND
net VIN
net VCTRL
net SW_OUT
net E_OUT
net G_OUT
source VS 5V
source VC 3V
switch S1
vcvs E1 2
vccs G1 1mS
resistor R1 1k
resistor R2 1k
resistor R3 1k
connect VS.minus, VC.minus, S1.ctrl_n, E1.ctrl_n, G1.ctrl_n, E1.n_out, G1.n_out, R1.p2, R2.p2, R3.p2 to GND
connect VS.plus, S1.p1, E1.ctrl_p, G1.ctrl_p to VIN
connect VC.plus, S1.ctrl_p to VCTRL
connect S1.p2, R1.p1 to SW_OUT
connect E1.p_out, R2.p1 to E_OUT
connect G1.p_out, R3.p1 to G_OUT
simulate op
";
    let report = compile_source(source, CompileOptions::all_outputs());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let asc = String::from_utf8(
        export_report(&report, ExportFormat::Ltspice, ExportOptions::default())
            .unwrap()
            .bytes,
    )
    .unwrap();

    let mut wire_or_flag_points = std::collections::BTreeSet::new();
    let mut symbols = Vec::new();
    for line in asc.lines() {
        let parts: Vec<_> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["WIRE", x1, y1, x2, y2] => {
                wire_or_flag_points
                    .insert((x1.parse::<i32>().unwrap(), y1.parse::<i32>().unwrap()));
                wire_or_flag_points
                    .insert((x2.parse::<i32>().unwrap(), y2.parse::<i32>().unwrap()));
            }
            ["FLAG", x, y, _] => {
                wire_or_flag_points.insert((x.parse::<i32>().unwrap(), y.parse::<i32>().unwrap()));
            }
            ["SYMBOL", name, x, y, tf] => {
                symbols.push((
                    (*name).to_string(),
                    x.parse::<i32>().unwrap(),
                    y.parse::<i32>().unwrap(),
                    (*tf).to_string(),
                ));
            }
            _ => {}
        }
    }

    // Real LTspice native .asy pin coordinates:
    let expected_native_pins: &[(&str, &[(i32, i32)])] = &[
        ("sw", &[(0, 16), (0, 96), (-48, 80), (-48, 32)]),
        ("e", &[(0, 16), (0, 96), (-48, 32), (-48, 80)]),
        ("g", &[(0, 96), (0, 16), (-48, 32), (-48, 80)]),
    ];
    for (sym_name, pins) in expected_native_pins {
        let (_, sx, sy, tf) = symbols
            .iter()
            .find(|(name, _, _, _)| name == sym_name)
            .unwrap_or_else(|| panic!("missing SYMBOL {sym_name} in:\n{asc}"));
        for &(dx, dy) in *pins {
            let (rx, ry) = apply_ltspice_transform(tf, dx, dy);
            let pt = (sx + rx, sy + ry);
            assert!(
                wire_or_flag_points.contains(&pt),
                "SYMBOL {sym_name} ({sx},{sy},{tf}) native pin ({dx},{dy}) -> {pt:?} not connected to any WIRE/FLAG in:\n{asc}"
            );
        }
    }
}

#[test]
fn ltspice_opamp_subcircuits_translate_ternary_and_space_directives() {
    for model in ["KESSETSU_OPAMP_V1", "KESSETSU_OPAMP_V2", "LM358", "TL072"] {
        let source = format!(
            "\
net GND
net VCC
net VEE
net IN
net OUT
source VP 12V
source VN 12V
source VIN 1V
opamp U1 {model}
resistor RL 10k
connect VP.plus, U1.vcc to VCC
connect VP.minus, VN.plus, VIN.minus, RL.p2 to GND
connect VN.minus, U1.vee to VEE
connect VIN.plus, U1.in_p to IN
connect U1.in_n, U1.out, RL.p1 to OUT
simulate op
simulate tran 10us 1ms
"
        );
        let report = compile_source(&source, CompileOptions::all_outputs());
        assert!(!report.has_errors(), "{model}: {:?}", report.diagnostics);
        let asc = String::from_utf8(
            export_report(&report, ExportFormat::Ltspice, ExportOptions::default())
                .unwrap()
                .bytes,
        )
        .unwrap();
        assert!(
            asc.contains(&format!(".subckt {model}")),
            "{model}: missing subckt:\n{asc}"
        );
        assert!(
            asc.contains("V=if("),
            "{model}: missing LTspice if() rail clamp:\n{asc}"
        );
        assert!(
            !asc.contains('?'),
            "{model}: raw Ngspice '?' ternary leaked into LTspice .asc:\n{asc}"
        );

        let text_ys: Vec<i32> = asc
            .lines()
            .filter_map(|line| {
                let parts: Vec<_> = line.split_whitespace().collect();
                (parts.first() == Some(&"TEXT"))
                    .then(|| parts.get(2).and_then(|y| y.parse::<i32>().ok()))
                    .flatten()
            })
            .collect();
        assert!(text_ys.len() >= 3, "{model}: {text_ys:?}");
        for pair in text_ys.windows(2) {
            assert!(
                pair[1] - pair[0] >= 28,
                "{model}: TEXT directives overlap ({} -> {}):\n{asc}",
                pair[0],
                pair[1]
            );
        }
    }
}

#[test]
fn ltspice_ic_emits_resolved_numeric_value_with_flag_and_k_cards_are_clean() {
    let source = "\
param VINIT: V = 1.25V
net GND
net DRIVE
net IN
net OUT
source V1 5V
resistor RS 10
inductor L1 1mH
inductor PRI 4mH
couple K1 L1 PRI 0.98
couple T1 L1 PRI 0.95
capacitor C1 100nF
resistor RL 1k
connect V1.minus, L1.p2, PRI.p2, C1.p2, RL.p2 to GND
connect V1.plus, RS.p1 to DRIVE
connect RS.p2, L1.p1 to IN
connect PRI.p1, C1.p1, RL.p1 to OUT
initial V(OUT) = {VINIT}
simulate tran 10us 1ms uic
";
    let report = compile_source(source, CompileOptions::all_outputs());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let asc = String::from_utf8(
        export_report(&report, ExportFormat::Ltspice, ExportOptions::default())
            .unwrap()
            .bytes,
    )
    .unwrap();

    assert!(
        asc.contains("!.ic V(OUT)=1.25\n"),
        "expected resolved numeric .ic:\n{asc}"
    );
    assert!(
        !asc.contains("{VINIT}"),
        "raw parameter expression must not leak into LTspice .ic:\n{asc}"
    );
    assert!(
        asc.lines()
            .any(|line| line.starts_with("FLAG ") && line.ends_with(" OUT")),
        "missing FLAG for .ic net OUT:\n{asc}"
    );
    assert!(
        asc.contains("SYMATTR InstName L_PRI\n"),
        "non-L inductor must receive L_ prefix:\n{asc}"
    );
    assert!(
        asc.contains("!K1 L1 L_PRI 0.98\n"),
        "K-prefixed coupling must not get KK double prefix:\n{asc}"
    );
    assert!(
        !asc.contains("!KK1"),
        "double KK prefix must never appear:\n{asc}"
    );
    assert!(
        asc.contains("!K_T1 L1 L_PRI 0.95\n"),
        "non-K coupling must receive K_ prefix:\n{asc}"
    );
}

#[test]
fn kicad_emits_real_symbol_graphics_dynamic_paper_and_source_bom_flags() {
    let source = "\
net GND
net VCC
net VEE
net IN
net N1
net N2
net N3
net N4
net N5
net OUT
source VP 12V
source VN 12V
source VIN 1V
current_source I1 1mA
resistor R1 1k
capacitor C1 100nF
inductor L1 1mH
diode D1 BZX84C5V1
transistor Q1 npn 2N3904
mosfet M1 IRF540
jfet J1 2N5457
opamp U1 KESSETSU_OPAMP_V1
switch S1
vcvs E1 2
connect VP.plus, U1.vcc, R1.p1 to VCC
connect VN.minus, U1.vee to VEE
connect VP.minus, VN.plus, VIN.minus, I1.minus, C1.p2, D1.p1, Q1.e, M1.s, J1.s, S1.ctrl_n, E1.ctrl_n, E1.n_out to GND
connect VIN.plus, Q1.b, S1.ctrl_p to IN
connect R1.p2, Q1.c, C1.p1, L1.p1 to N1
connect L1.p2, D1.p2, M1.g, M1.d to N2
connect I1.plus, J1.d, J1.g, S1.p1 to N3
connect S1.p2, E1.ctrl_p to N4
connect E1.p_out, U1.in_p to N5
connect U1.in_n, U1.out to OUT
part R1 manufacturer=\"Yageo\" mpn=\"RC0603FR-071KL\" footprint=\"Resistor_SMD:R_0603_1608Metric\" pin_map=\"p1:1,p2:2\"
";
    let report = compile_source(source, CompileOptions::all_outputs());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    let kicad = String::from_utf8(
        export_report(&report, ExportFormat::Kicad, ExportOptions::default())
            .unwrap()
            .bytes,
    )
    .unwrap();

    assert!(
        !kicad.contains("(rectangle "),
        "KiCad symbols must use real symbol graphics, not placeholder rectangles"
    );
    assert!(kicad.contains("(polyline "), "missing polyline primitives");
    assert!(kicad.contains("(circle "), "missing circle primitives");
    assert!(kicad.contains("(arc "), "missing inductor arc primitives");
    assert!(
        kicad.contains("(pin_names (offset 1.016))"),
        "multi-pin active symbols should expose pin names"
    );
    // Abstract sources (VP, VN, VIN, I1, E1) must be excluded from BOM and board.
    for src_id in ["VP", "VN", "VIN", "I1", "E1"] {
        let instance_line = kicad
            .lines()
            .find(|line| line.contains(&format!("(lib_id \"Kessetsu:NL_{src_id}\")")))
            .unwrap_or_else(|| panic!("missing instance {src_id}"));
        assert!(
            instance_line.contains("(in_bom no) (on_board no)"),
            "{src_id} must have (in_bom no) (on_board no): {instance_line}"
        );
    }
    // Physical component R1 stays in BOM and on board.
    let r1_line = kicad
        .lines()
        .find(|line| line.contains("(lib_id \"Kessetsu:NL_R1\")"))
        .expect("R1 instance");
    assert!(
        r1_line.contains("(in_bom yes) (on_board yes)"),
        "R1 must stay in BOM: {r1_line}"
    );

    // Small circuit selects A4 paper; large 4-stage amplifier auto-scales above A4.
    let small_kicad = String::from_utf8(
        export_report(
            &compile_fixture(),
            ExportFormat::Kicad,
            ExportOptions::default(),
        )
        .unwrap()
        .bytes,
    )
    .unwrap();
    assert!(small_kicad.contains("(paper \"A4\")"));

    let large_source = format!(
        "{}\n\
net GND\nnet VCC\nnet VEE\nnet SRC\nnet IN\nnet OUT\n\
source VP 15V\nsource VN 15V\nsource VIN sine_ac(0V, 6mV, 1kHz, 1V)\n\
resistor RS 50\nresistor RL 8\nuse Amplifier U1\n\
connect VP.plus to VCC\nconnect VP.minus to GND\nconnect VN.plus to GND\nconnect VN.minus to VEE\n\
connect VIN.plus to SRC\nconnect VIN.minus to GND\nconnect RS.p1 to SRC\nconnect RS.p2 to IN\n\
connect U1.in to IN\nconnect U1.out to OUT\nconnect U1.vcc to VCC\nconnect U1.vee to VEE\n\
connect U1.gnd to GND\nconnect RL.p1 to OUT\nconnect RL.p2 to GND\nsimulate op\n",
        include_str!("../../examples/assignment-amplifier/reference_design.kess")
    );
    let large_report = compile_source(&large_source, CompileOptions::all_outputs());
    assert!(!large_report.has_errors(), "{:?}", large_report.diagnostics);
    let large_kicad = String::from_utf8(
        export_report(&large_report, ExportFormat::Kicad, ExportOptions::default())
            .unwrap()
            .bytes,
    )
    .unwrap();
    assert!(
        large_kicad.contains("(paper \"A3\")")
            || large_kicad.contains("(paper \"A2\")")
            || large_kicad.contains("(paper \"A1\")"),
        "large schematic must auto-select paper larger than A4"
    );
}

#[test]
fn non_visual_exports_decoupled_from_layout_and_standalone_spice_and_exact_bom() {
    let source = "\
net GND
net IN
net MID
net OUT
source VIN ac(1V)
resistor R1 10.01k
resistor R2 10.04k
resistor R3 10.01k
capacitor C1 100nF
connect VIN.minus, C1.p2 to GND
connect VIN.plus, R1.p1 to IN
connect R1.p2, R2.p1 to MID
connect R2.p2, R3.p1 to OUT
connect R3.p2, C1.p1 to GND
simulate op
simulate ac dec 20 10Hz 100kHz
";
    // Compile WITHOUT layout (`generate_layout: false`)!
    let report = compile_source(source, CompileOptions::default());
    assert!(!report.has_errors(), "{:?}", report.diagnostics);
    assert!(report.schematic.is_none());

    // Internal Ngspice runner netlist keeps .control / wrdata / quit.
    let runner_spice = report.spice_netlist.as_deref().unwrap();
    assert!(runner_spice.contains(".control"));
    assert!(runner_spice.contains("wrdata "));

    // Standalone ExportFormat::Spice succeeds without schematic and is clean standard SPICE.
    let spice_artifact =
        export_report(&report, ExportFormat::Spice, ExportOptions::default()).unwrap();
    let standalone = String::from_utf8(spice_artifact.bytes).unwrap();
    assert!(standalone.contains(".op\n"), "{standalone}");
    assert!(
        standalone.contains(".ac dec 20 10 100000\n"),
        "{standalone}"
    );
    assert!(standalone.ends_with(".end\n"), "{standalone}");
    assert!(!standalone.contains(".control"), "{standalone}");
    assert!(!standalone.contains("wrdata"), "{standalone}");
    assert!(!standalone.contains("quit"), "{standalone}");

    // BOM CSV succeeds without schematic and groups by exact canonical quantity (not 3-sig-fig label).
    let bom_artifact =
        export_report(&report, ExportFormat::BomCsv, ExportOptions::default()).unwrap();
    let bom = String::from_utf8(bom_artifact.bytes).unwrap();
    assert!(
        bom.contains("\"2\",\"R1;R3\",\"Resistor\",\"10.01 kΩ\""),
        "identical 10.01k resistors should group together:\n{bom}"
    );
    assert!(
        bom.contains("\"1\",\"R2\",\"Resistor\",\"10.04 kΩ\""),
        "10.04k resistor must NOT collapse into 10.01k row:\n{bom}"
    );

    // Handoff JSON succeeds without schematic.
    let handoff =
        export_report(&report, ExportFormat::HandoffJson, ExportOptions::default()).unwrap();
    let handoff_json: serde_json::Value = serde_json::from_slice(&handoff.bytes).unwrap();
    assert_eq!(handoff_json["counts"]["electrical_components"], 4);
}

#[test]
fn canonical_examples_export_cleanly_to_kicad_and_ltspice() {
    let examples = [
        (
            "rc_low_pass",
            include_str!("../../examples/rc_low_pass.kess"),
        ),
        (
            "common_emitter",
            include_str!("../../examples/common_emitter.kess"),
        ),
        (
            "power_amplifier",
            include_str!("../../examples/power_amplifier.kess"),
        ),
        (
            "reusable_amplifiers",
            include_str!("../../examples/reusable_amplifiers.kess"),
        ),
        (
            "switched_sample_hold",
            include_str!("../../examples/switched_sample_hold.kess"),
        ),
        (
            "current_sense_amplifier",
            include_str!("../../examples/current_sense_amplifier.kess"),
        ),
        (
            "zener_shunt_regulator",
            include_str!("../../examples/zener_shunt_regulator.kess"),
        ),
    ];
    for (name, source) in examples {
        let report = compile_source(source, CompileOptions::all_outputs());
        assert!(!report.has_errors(), "{name}: {:?}", report.diagnostics);
        for format in [ExportFormat::Kicad, ExportFormat::Ltspice] {
            let artifact = export_report(&report, format, ExportOptions::default())
                .unwrap_or_else(|err| panic!("{name} {format:?} failed: {err}"));
            assert!(artifact.connectivity_verified, "{name} {format:?}");
        }
    }
}
