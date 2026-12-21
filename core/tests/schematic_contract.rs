use kessetsu_core::compiler::{CompileOptions, compile_source};
use kessetsu_core::component::{PinFlow, component_definition};
use kessetsu_core::ir::{BJTPolarity, ComponentKind, FETPolarity};
use kessetsu_core::schematic::{SCHEMATIC_SCHEMA_VERSION, TextRole, generate_schematic};
use kessetsu_core::{parse_program, schematic_svg};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const CORPUS: &[(&str, &str)] = &[
    ("minimal", include_str!("fixtures/valid/minimal.kess")),
    (
        "rc_filter",
        include_str!("fixtures/benchmarks/rc_filter.kess"),
    ),
    (
        "wheatstone",
        include_str!("../../examples/wheatstone_bridge.kess"),
    ),
    (
        "gain_stage",
        include_str!("fixtures/benchmarks/gain_stage.kess"),
    ),
    (
        "high_fanout",
        include_str!("fixtures/schematic/high_fanout.kess"),
    ),
    (
        "power_amplifier",
        include_str!("fixtures/benchmarks/power_amplifier.kess"),
    ),
    (
        "inverting_amplifier",
        include_str!("fixtures/schematic/inverting_amplifier.kess"),
    ),
    (
        "differential_pair",
        include_str!("fixtures/schematic/differential_pair.kess"),
    ),
    (
        "mosfet_common_source",
        include_str!("fixtures/schematic/mosfet_common_source.kess"),
    ),
    (
        "rlc_ladder",
        include_str!("fixtures/schematic/rlc_ladder.kess"),
    ),
    (
        "diode_clamp",
        include_str!("fixtures/schematic/diode_clamp.kess"),
    ),
    (
        "bjt_common_emitter",
        include_str!("fixtures/schematic/bjt_common_emitter.kess"),
    ),
    (
        "summing_amplifier",
        include_str!("fixtures/schematic/summing_amplifier.kess"),
    ),
    (
        "dense_bias_network",
        include_str!("fixtures/schematic/dense_bias_network.kess"),
    ),
    (
        "loaded_filter",
        include_str!("../../examples/loaded_filter.kess"),
    ),
    (
        "transistor_driver",
        include_str!("../../examples/transistor_driver.kess"),
    ),
    (
        "reusable_filters",
        include_str!("../../examples/reusable_filters.kess"),
    ),
    (
        "reusable_amplifiers",
        include_str!("../../examples/reusable_amplifiers.kess"),
    ),
];

fn schematic(source: &str) -> kessetsu_core::schematic::Schematic {
    let report = compile_source(source, CompileOptions::all_outputs());
    assert!(
        !report.has_errors(),
        "diagnostics: {:?}",
        report.diagnostics
    );
    report.schematic.expect("schematic was requested")
}

fn svg_hash(source: &str) -> String {
    let svg = schematic_svg::render_svg(&schematic(source));
    format!("{:x}", Sha256::digest(svg.as_bytes()))
}

#[test]
fn loaded_filter_uses_one_clear_multiway_junction() {
    let loaded = schematic(include_str!("../../examples/loaded_filter.kess"));
    let output = loaded.nets.iter().find(|net| net.name == "OUT").unwrap();
    let junctions = loaded
        .junctions
        .iter()
        .filter(|junction| junction.net == output.id)
        .collect::<Vec<_>>();
    assert_eq!(junctions.len(), 1);
    assert!(
        loaded
            .components
            .iter()
            .flat_map(|component| &component.pins)
            .all(|pin| pin.point != junctions[0].point),
        "a branch hub must use the clear pin escape instead of stacking a second junction on a component pin"
    );
}

#[test]
fn complementary_branches_follow_rail_roles_not_reference_order() {
    let schematic = schematic(include_str!("fixtures/schematic/dense_bias_network.kess"));
    let position = |id: &str| {
        schematic
            .components
            .iter()
            .find(|component| component.id == id)
            .unwrap()
            .origin
            .y
    };
    // DOWN sorts before UP lexically, but the positive branch belongs above
    // the negative branch, including their attached emitter-ballast devices.
    assert!(position("Q_UP") < position("Q_DOWN"));
    assert!(position("R_BALLAST_UP") < position("R_BALLAST_DOWN"));
}

#[test]
fn corpus_is_connectivity_verified_and_passes_quality_gates() {
    for (name, source) in CORPUS {
        let schematic = schematic(source);
        assert_eq!(schematic.schema_version, SCHEMATIC_SCHEMA_VERSION);
        assert!(
            schematic.connectivity.verified,
            "{name}: {:?}",
            schematic.connectivity.errors
        );
        assert_eq!(
            schematic.connectivity.expected_connected_pins,
            schematic.connectivity.represented_connected_pins,
            "{name}"
        );
        assert!(
            schematic.quality.passed,
            "{name}: {:?}; crossings={:?}; nets={:?}",
            schematic.quality, schematic.crossings, schematic.nets
        );
    }
}

#[test]
fn component_pin_anchors_come_from_the_shared_catalog() {
    let source = include_str!("fixtures/benchmarks/power_amplifier.kess");
    let report = compile_source(source, CompileOptions::all_outputs());
    let circuit = report.ir.expect("IR was requested");
    let schematic = report.schematic.expect("schematic was requested");

    for component in &circuit.components {
        let expected: BTreeSet<_> = component_definition(&component.kind)
            .pins
            .iter()
            .map(|pin| pin.name)
            .collect();
        let actual: BTreeSet<_> = schematic
            .components
            .iter()
            .find(|candidate| candidate.id == component.id)
            .expect("every IR component must be placed")
            .pins
            .iter()
            .map(|pin| pin.name.as_str())
            .collect();
        assert_eq!(actual, expected, "{}", component.id);
    }
}

#[test]
fn schematic_json_and_svg_are_byte_stable_across_repeated_compiles() {
    for (name, source) in CORPUS {
        let first = schematic(source);
        let second = schematic(source);
        assert_eq!(
            serde_json::to_vec(&first).expect("schematic should serialize"),
            serde_json::to_vec(&second).expect("schematic should serialize"),
            "{name} JSON changed"
        );
        assert_eq!(
            schematic_svg::render_svg(&first),
            schematic_svg::render_svg(&second),
            "{name} SVG changed"
        );
    }
}

#[test]
fn declaration_and_connection_order_do_not_change_schematic() {
    let first = "net GND\nnet IN\nnet OUT\nsource VIN ac(1V)\nresistor R1 1k\ncapacitor C1 159nF\nconnect VIN.minus, C1.p2 to GND\nconnect VIN.plus, R1.p1 to IN\nconnect R1.p2, C1.p1 to OUT\n";
    let reordered = "capacitor C1 159nF\nresistor R1 1k\nsource VIN ac(1V)\nnet OUT\nnet IN\nnet GND\nconnect C1.p1, R1.p2 to OUT\nconnect R1.p1, VIN.plus to IN\nconnect C1.p2, VIN.minus to GND\n";
    assert_eq!(
        serde_json::to_vec(&schematic(first)).unwrap(),
        serde_json::to_vec(&schematic(reordered)).unwrap()
    );
}

#[test]
fn high_fanout_and_supply_nets_use_semantic_labels() {
    let fanout = schematic(include_str!("fixtures/schematic/high_fanout.kess"));
    assert!(fanout.labels.iter().any(|label| label.text == "BUS"));
    assert!(fanout.labels.iter().any(|label| label.text == "0"));

    let gain = schematic(include_str!("fixtures/benchmarks/gain_stage.kess"));
    assert!(gain.labels.iter().any(|label| label.text == "VCC"));
    assert!(gain.labels.iter().any(|label| label.text == "VEE"));
}

#[test]
fn semantic_labels_are_anchored_to_the_attached_pin() {
    for (name, source) in CORPUS {
        let schematic = schematic(source);
        for label in &schematic.labels {
            let component = schematic
                .components
                .iter()
                .find(|component| component.id == label.attached_to.component)
                .unwrap_or_else(|| panic!("{name}: missing component for {}", label.id));
            let pin = component
                .pins
                .iter()
                .find(|pin| pin.name == label.attached_to.pin)
                .unwrap_or_else(|| panic!("{name}: missing pin for {}", label.id));
            assert_eq!(
                label.point, pin.point,
                "{name}: {} is visually detached",
                label.id
            );
            assert_eq!(
                label.side, pin.side,
                "{name}: {} faces the wrong way",
                label.id
            );
        }
        assert_eq!(
            schematic.quality.detached_semantic_labels, 0,
            "{name}: quality gate missed a detached semantic label"
        );
    }
}

#[test]
fn component_text_is_owned_by_the_schematic_contract_and_stays_collision_free() {
    for (name, source) in CORPUS {
        let schematic = schematic(source);
        for component in &schematic.components {
            let references = schematic
                .texts
                .iter()
                .filter(|text| text.component == component.id && text.role == TextRole::Reference)
                .count();
            assert_eq!(references, 1, "{name}: {} reference", component.id);
            for text in schematic
                .texts
                .iter()
                .filter(|text| text.component == component.id)
            {
                assert!(
                    (0..8).contains(&text.offset_eighths.x)
                        && (0..8).contains(&text.offset_eighths.y),
                    "{name}: {} has a non-canonical fine text offset {:?}",
                    text.id,
                    text.offset_eighths
                );
                let baseline_x = text.point.x * 8 + text.offset_eighths.x;
                if text.anchor == kessetsu_core::schematic::TextAnchor::Start
                    && baseline_x >= component.bounds.max.x * 8
                {
                    assert!(
                        baseline_x >= component.bounds.max.x * 8 + 4,
                        "{name}: {} right-side text is too close to the symbol",
                        text.id
                    );
                }
            }
            if component
                .value
                .as_deref()
                .is_some_and(|value| !value.is_empty())
            {
                assert!(
                    schematic.texts.iter().any(|text| {
                        text.component == component.id && text.role == TextRole::Value
                    }),
                    "{name}: {} value is missing",
                    component.id
                );
            }
            if matches!(
                component.symbol,
                kessetsu_core::component::CatalogSymbol::Resistor
                    | kessetsu_core::component::CatalogSymbol::Capacitor
                    | kessetsu_core::component::CatalogSymbol::Inductor
                    | kessetsu_core::component::CatalogSymbol::Diode
            ) && matches!(
                component.orientation,
                kessetsu_core::schematic::Orientation::Right
                    | kessetsu_core::schematic::Orientation::Left
            ) && let (Some(reference), Some(value)) = (
                schematic.texts.iter().find(|text| {
                    text.component == component.id && text.role == TextRole::Reference
                }),
                schematic
                    .texts
                    .iter()
                    .find(|text| text.component == component.id && text.role == TextRole::Value),
            ) {
                assert_ne!(
                    reference.point.y * 8 + reference.offset_eighths.y,
                    value.point.y * 8 + value.offset_eighths.y,
                    "{name}: {} reference/value share a text row",
                    component.id
                );
            }
        }
        assert_eq!(schematic.quality.text_symbol_collisions, 0, "{name}");
        assert_eq!(schematic.quality.text_wire_collisions, 0, "{name}");
        assert_eq!(schematic.quality.text_text_collisions, 0, "{name}");
        assert_eq!(schematic.quality.text_label_collisions, 0, "{name}");
        assert_eq!(schematic.quality.detached_component_texts, 0, "{name}");
        assert_eq!(
            schematic.quality.component_text_pair_violations, 0,
            "{name}"
        );
    }
}

#[test]
fn bjt_emitter_arrows_render_as_crisp_filled_markers() {
    for (name, source, expected_arrows) in [
        ("power_amplifier", CORPUS[5].1, 2),
        ("differential_pair", CORPUS[7].1, 2),
        ("bjt_common_emitter", CORPUS[11].1, 1),
    ] {
        let svg = schematic_svg::render_svg(&schematic(source));
        assert_eq!(
            svg.matches("class=\"emitter-arrow\"").count(),
            expected_arrows,
            "{name}"
        );
        assert_eq!(
            svg.matches("fill=\"#172033\" stroke=\"none\"/>").count(),
            expected_arrows,
            "{name}"
        );
    }
}

#[test]
fn compact_passive_chains_use_direct_aligned_connections() {
    for (name, source, endpoints) in [
        ("minimal", CORPUS[0].1, ("V1", "R1")),
        ("rc_filter", CORPUS[1].1, ("R1", "C1")),
    ] {
        let schematic = schematic(source);
        let wire = schematic
            .wires
            .iter()
            .find(|wire| {
                let serialized = serde_json::to_string(&[&wire.start, &wire.end]).unwrap();
                serialized.contains(endpoints.0) && serialized.contains(endpoints.1)
            })
            .unwrap_or_else(|| panic!("{name}: missing direct connection"));
        assert_eq!(wire.points.len(), 2, "{name}: {:?}", wire.points);
        let start = wire.points[0];
        let end = wire.points[1];
        assert!(
            start.x == end.x || start.y == end.y,
            "{name}: {:?}",
            wire.points
        );
        assert_eq!(
            schematic.quality.aligned_wire_coverage_per_mille, 1_000,
            "{name}"
        );
    }
}

#[test]
fn dual_supply_sources_form_a_compact_power_block() {
    let schematic = schematic(CORPUS[3].1);
    let vp = schematic
        .components
        .iter()
        .find(|component| component.id == "VP")
        .unwrap();
    let vn = schematic
        .components
        .iter()
        .find(|component| component.id == "VN")
        .unwrap();
    assert_eq!(vp.bounds.min.y, vn.bounds.min.y);
    assert!(vp.bounds.max.x < vn.bounds.min.x || vn.bounds.max.x < vp.bounds.min.x);
}

#[test]
fn small_parallel_networks_use_shared_horizontal_rails() {
    let schematic = schematic(include_str!("fixtures/schematic/parallel_branches.kess"));
    assert!(schematic.connectivity.verified);
    assert!(schematic.quality.passed, "{:?}", schematic.quality.issues);
    let top_pins: Vec<_> = schematic
        .components
        .iter()
        .map(|component| component.pins.iter().map(|pin| pin.point.y).min().unwrap())
        .collect();
    let bottom_pins: Vec<_> = schematic
        .components
        .iter()
        .map(|component| component.pins.iter().map(|pin| pin.point.y).max().unwrap())
        .collect();
    assert!(top_pins.windows(2).all(|pair| pair[0] == pair[1]));
    assert!(bottom_pins.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn grounded_output_loads_align_below_their_active_driver() {
    let schematic = schematic(include_str!("fixtures/schematic/opamp_output_load.kess"));
    let output_x = schematic
        .components
        .iter()
        .find(|component| component.id == "U1")
        .and_then(|component| component.pins.iter().find(|pin| pin.name == "out"))
        .map(|pin| pin.point.x)
        .unwrap();
    let load_x = schematic
        .components
        .iter()
        .find(|component| component.id == "R1")
        .and_then(|component| component.pins.iter().find(|pin| pin.name == "p1"))
        .map(|pin| pin.point.x)
        .unwrap();

    assert_eq!(load_x, output_x);
    assert!(schematic.connectivity.verified);
    assert!(schematic.quality.passed, "{:?}", schematic.quality.issues);
}

#[test]
fn direct_generator_accepts_only_typed_ir() {
    let source = include_str!("fixtures/valid/minimal.kess");
    let program = parse_program(source).unwrap().flatten().unwrap();
    let circuit = kessetsu_core::ir::ast_to_ir(&program).unwrap();
    let schematic = generate_schematic(&circuit).unwrap();
    assert!(schematic.connectivity.verified);
}

#[test]
fn shared_catalog_exposes_semantic_pin_flow_for_layout() {
    for (kind, pin, expected) in [
        (ComponentKind::Resistor, "p1", PinFlow::Passive),
        (ComponentKind::VoltageSource, "plus", PinFlow::Output),
        (ComponentKind::OpAmp, "in_n", PinFlow::Input),
        (ComponentKind::OpAmp, "out", PinFlow::Output),
        (ComponentKind::OpAmp, "vcc", PinFlow::Power),
        (ComponentKind::BJT(BJTPolarity::NPN), "b", PinFlow::Input),
        (
            ComponentKind::MOSFET(FETPolarity::NMOS),
            "d",
            PinFlow::Conduction,
        ),
    ] {
        let actual = component_definition(&kind)
            .pins
            .iter()
            .find(|candidate| candidate.name == pin)
            .map(|candidate| candidate.flow);
        assert_eq!(actual, Some(expected), "{kind:?}.{pin}");
    }
}

#[test]
fn local_signal_nets_remain_explicitly_wired() {
    for (name, source) in CORPUS {
        let schematic = schematic(source);
        assert_eq!(
            schematic.quality.local_signal_label_pins, 0,
            "{name} hid local signal pins behind labels"
        );
        assert_eq!(
            schematic.quality.explicit_wire_coverage_per_mille, 1_000,
            "{name} did not explicitly wire every local signal pin"
        );
    }
}

#[test]
fn topology_patterns_preserve_conventional_stage_geometry() {
    let power = schematic(CORPUS[5].1);
    let center_x = |id: &str| {
        let component = power
            .components
            .iter()
            .find(|component| component.id == id)
            .unwrap();
        component.bounds.min.x + component.bounds.max.x
    };
    assert!(center_x("VIN") < center_x("U1"));
    assert!(center_x("U1") < center_x("U2"));
    assert!(center_x("U2") < center_x("U3"));
    assert!(center_x("U3") < center_x("QN"));
    assert!(center_x("QN") < center_x("RL"));

    let pair = schematic(CORPUS[7].1);
    let q1 = pair
        .components
        .iter()
        .find(|component| component.id == "Q1")
        .unwrap();
    let q2 = pair
        .components
        .iter()
        .find(|component| component.id == "Q2")
        .unwrap();
    assert!(!q1.mirrored_x);
    assert!(q2.mirrored_x);
    assert_eq!(q1.bounds.min.y, q2.bounds.min.y);

    let bridge = schematic(CORPUS[2].1);
    assert_eq!(bridge.crossings.len(), 0);
    let rx = bridge
        .components
        .iter()
        .find(|component| component.id == "Rx")
        .unwrap();
    assert!(matches!(
        rx.orientation,
        kessetsu_core::schematic::Orientation::Right | kessetsu_core::schematic::Orientation::Left
    ));

    for source in [CORPUS[8].1, CORPUS[11].1] {
        let stage = schematic(source);
        let active = stage
            .components
            .iter()
            .find(|component| component.id == "M1" || component.id == "Q1")
            .unwrap();
        let upper = stage
            .components
            .iter()
            .find(|component| component.id == "RD" || component.id == "RC")
            .unwrap();
        let lower = stage
            .components
            .iter()
            .find(|component| component.id == "RS" || component.id == "RE")
            .unwrap();
        assert!(upper.bounds.max.y < active.bounds.min.y);
        assert!(active.bounds.max.y < lower.bounds.min.y);
    }
}

#[test]
fn svg_visual_golden_hashes_are_cross_platform_stable() {
    for (name, source, expected) in [
        (
            "minimal",
            CORPUS[0].1,
            "88a4e03e67cc5e2306e041e2b6fd9c3802bdb9deb09388e8e01eb56909d73b3a",
        ),
        (
            "rc_filter",
            CORPUS[1].1,
            "913edbec76914a933de1af908b51036ba9fa69fd256f815888bd3332526a9c3c",
        ),
        (
            "wheatstone",
            CORPUS[2].1,
            "43a517dfc9680e7ff81c8c8483694f5685907903f7a39c7beb87716c5c90d008",
        ),
        (
            "gain_stage",
            CORPUS[3].1,
            "81bd3642b99c8f040485f9c08fdcb354a50e09a87cc0e1fd51e2f1ee35fe8ead",
        ),
        (
            "high_fanout",
            CORPUS[4].1,
            "2d690ff94ad3d17d0796c3f7c696ea45f6267a7743e186db8a16e81da8863eb8",
        ),
        (
            "power_amplifier",
            CORPUS[5].1,
            "ea4693400d7fbc536d770245dcfcd471543b161524ec0f47b775cc7c95516f2b",
        ),
    ] {
        let actual = svg_hash(source);
        assert_eq!(actual, expected, "{name}");
    }
}

fn component<'a>(
    schematic: &'a kessetsu_core::schematic::Schematic,
    id: &str,
) -> &'a kessetsu_core::schematic::SchematicComponent {
    schematic
        .components
        .iter()
        .find(|component| component.id == id)
        .unwrap_or_else(|| panic!("component {id} is missing"))
}

#[test]
fn repeated_amplifier_stages_share_a_row_with_feedback_below() {
    let schematic = schematic(include_str!("../../examples/reusable_amplifiers.kess"));
    let first = component(&schematic, "FIRST_U1");
    let second = component(&schematic, "SECOND_U1");
    assert_eq!(first.origin.y, second.origin.y);
    for (amplifier, feedback) in [(first, "FIRST_RF"), (second, "SECOND_RF")] {
        let feedback = component(&schematic, feedback);
        assert!(feedback.bounds.min.y > amplifier.bounds.max.y);
        assert!(feedback.bounds.max.x >= amplifier.bounds.min.x);
        assert!(feedback.bounds.min.x <= amplifier.bounds.max.x);
    }
    assert_eq!(schematic.quality.crossings, 0);
    assert!(schematic.quality.avoidable_wire_detour <= 8);
    assert!(schematic.quality.passed, "{:?}", schematic.quality.issues);
}

#[test]
fn controlled_switch_runs_left_to_right_with_sources_level_with_their_pins() {
    let schematic = schematic(include_str!("../../examples/switched_sample_hold.kess"));
    let switch = component(&schematic, "S1");
    let pin = |name: &str| {
        switch
            .pins
            .iter()
            .find(|pin| pin.name == name)
            .map(|pin| pin.point)
            .unwrap()
    };
    assert_eq!(pin("p1").y, pin("p2").y);
    assert!(pin("p1").x < pin("p2").x);
    assert!(pin("ctrl_p").y > pin("p1").y);
    assert!(component(&schematic, "VIN").origin.y < component(&schematic, "VCLK").origin.y);
    assert_eq!(schematic.quality.crossings, 0);
    assert!(schematic.quality.avoidable_wire_detour <= 8);
    assert!(schematic.quality.passed, "{:?}", schematic.quality.issues);
}

#[test]
fn unnamed_supply_rail_feeds_bias_and_collector_resistors_from_above() {
    let schematic = schematic(include_str!("../../examples/common_emitter.kess"));
    let transistor = component(&schematic, "Q1");
    for id in ["R1", "Rc"] {
        let resistor = component(&schematic, id);
        assert!(
            resistor.bounds.max.y < transistor.bounds.min.y,
            "{id} should sit above Q1"
        );
        assert!(
            resistor.bounds.max.y - resistor.bounds.min.y
                > resistor.bounds.max.x - resistor.bounds.min.x,
            "{id} should stand upright"
        );
    }
    for id in ["R2", "Re"] {
        assert!(component(&schematic, id).bounds.min.y > transistor.bounds.max.y);
    }
    assert!(component(&schematic, "Vcc").bounds.max.y < transistor.bounds.min.y);
    assert_eq!(schematic.quality.crossings, 0);
    assert!(schematic.quality.passed, "{:?}", schematic.quality.issues);
}

#[test]
fn user_named_fanout_net_is_not_treated_as_an_unnamed_supply_rail() {
    let schematic = schematic(include_str!("fixtures/schematic/high_fanout.kess"));
    let columns: BTreeSet<_> = schematic
        .components
        .iter()
        .filter(|component| component.id.starts_with('R'))
        .map(|component| component.origin.x)
        .collect();
    assert!(
        columns.len() > 1,
        "named bus loads should stay in compact columns"
    );
    assert!(schematic.quality.passed, "{:?}", schematic.quality.issues);
}

#[test]
fn four_pin_nmos_and_pmos_route_without_self_blocking() {
    let nmos_4pin = "\
net GND
net VDD
net GATE
net DRAIN
net SRC
net VSUB
source VP 5V
source VG 2.5V
source VB -1V
mosfet M1 IRF540
resistor RD 1k
resistor RS 220
resistor RB 10k
connect VP.plus, RD.p1 to VDD
connect VP.minus, VG.minus, VB.plus, RS.p2, RB.p2 to GND
connect VG.plus, M1.g to GATE
connect RD.p2, M1.d to DRAIN
connect M1.s, RS.p1 to SRC
connect VB.minus, M1.b, RB.p1 to VSUB
simulate op
";
    let pmos_4pin = "\
net GND
net VDD
net GATE
net DRAIN
net SRC
net VWELL
source VP 5V
source VG 1.5V
source VW 6V
mosfet M1 BSS84
resistor RD 1k
resistor RS 220
resistor RW 10k
connect VP.plus, RS.p1 to VDD
connect VP.minus, VG.minus, VW.minus, RD.p2, RW.p2 to GND
connect VG.plus, M1.g to GATE
connect RS.p2, M1.s to SRC
connect M1.d, RD.p1 to DRAIN
connect VW.plus, M1.b, RW.p1 to VWELL
simulate op
";
    for (name, source) in [("nmos_4pin", nmos_4pin), ("pmos_4pin", pmos_4pin)] {
        let report = compile_source(source, CompileOptions::all_outputs());
        assert!(
            !report.has_errors(),
            "{name} failed: {:?}",
            report.diagnostics
        );
        let sch = report.schematic.expect("schematic generated");
        assert!(
            sch.connectivity.verified,
            "{name}: {:?}",
            sch.connectivity.errors
        );
        let m1 = component(&sch, "M1");
        assert_eq!(m1.bounds.max.x - m1.bounds.min.x, 2, "{name} width");
        assert_eq!(m1.bounds.max.y - m1.bounds.min.y, 2, "{name} height");
        let bulk = m1
            .pins
            .iter()
            .find(|pin| pin.name == "b")
            .expect("bulk pin");
        assert!(
            bulk.escape.x < m1.bounds.min.x
                || bulk.escape.x > m1.bounds.max.x
                || bulk.escape.y < m1.bounds.min.y
                || bulk.escape.y > m1.bounds.max.y,
            "{name}: bulk escape {:?} must lie outside bounds {:?}",
            bulk.escape,
            m1.bounds
        );
    }
}

#[test]
fn four_stage_discrete_amplifiers_route_with_verified_connectivity() {
    let harness = "\
net GND
net VCC
net VEE
net SRC
net IN
net OUT
source VP 15V
source VN 15V
source VIN sine_ac(0V, 6mV, 1kHz, 1V)
resistor RS 50
resistor RL 8
use Amplifier U1
connect VP.plus to VCC
connect VP.minus to GND
connect VN.plus to GND
connect VN.minus to VEE
connect VIN.plus to SRC
connect VIN.minus to GND
connect RS.p1 to SRC
connect RS.p2 to IN
connect U1.in to IN
connect U1.out to OUT
connect U1.vcc to VCC
connect U1.vee to VEE
connect U1.gnd to GND
connect RL.p1 to OUT
connect RL.p2 to GND
simulate op
";
    let designs = [
        (
            "reference_design",
            include_str!("../../examples/assignment-amplifier/reference_design.kess"),
        ),
        (
            "claude-opus-5.5",
            include_str!("../../examples/assignment-amplifier/agent-designs/claude-opus-5.5.kess"),
        ),
        (
            "gemini-4-neon",
            include_str!("../../examples/assignment-amplifier/agent-designs/gemini-4-neon.kess"),
        ),
    ];
    let mut failures = Vec::new();
    for (name, design) in designs {
        let composed = format!("{design}\n{harness}");
        let report = compile_source(&composed, CompileOptions::all_outputs());
        if report.has_errors() {
            failures.push(format!("{name} failed: {:?}", report.diagnostics));
            continue;
        }
        let sch = report.schematic.expect("schematic generated");
        if !sch.connectivity.verified || !sch.connectivity.errors.is_empty() {
            failures.push(format!(
                "{name} connectivity errors: {:?}",
                sch.connectivity.errors
            ));
        }
        if !sch.quality.passed {
            failures.push(format!("{name} quality issues: {:?}", sch.quality.issues));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn svg_symbols_render_voltage_source_ground_flags_crossings_and_diode_variants() {
    // 1. VoltageSource (+ with both arms and upright screen-horizontal -) & symmetric Ground
    let minimal_svg = schematic_svg::render_svg(&schematic(CORPUS[0].1));
    assert!(
        minimal_svg.contains("M 0 0 v 7 M -10 7 h 20 M -7 12 h 14 M -4 17 h 8"),
        "Ground symbol must use symmetric absolute bars:\n{minimal_svg}"
    );
    // In Orientation::Down, VoltageSource has '+' at local (0.72, 0) with both H and V arms,
    // and '-' as local vertical bar at x = 1.28 (which rotates 90 deg to horizontal '—').
    assert!(
        minimal_svg.contains("M 18.88 0 H 27.2 M 23.04 -4.16 V 4.16 M 40.96 -4.16 V 4.16"),
        "VoltageSource (Down) must draw proper '+' near plus and horizontal '-' near minus:\n{minimal_svg}"
    );

    // 2. Dynamic signal flag width for long net names
    let long_flag_source = "\
net GND
net VERY_LONG_SIGNAL_BUS_NAME
source V1 5V
resistor R1 1k
resistor R2 1k
resistor R3 1k
resistor R4 1k
resistor R5 1k
resistor R6 1k
resistor R7 1k
resistor R8 1k
connect V1.minus, R1.p2, R2.p2, R3.p2, R4.p2, R5.p2, R6.p2, R7.p2, R8.p2 to GND
connect V1.plus, R1.p1, R2.p1, R3.p1, R4.p1, R5.p1, R6.p1, R7.p1, R8.p1 to VERY_LONG_SIGNAL_BUS_NAME
";
    let long_svg = schematic_svg::render_svg(&schematic(long_flag_source));
    let expected_w = "VERY_LONG_SIGNAL_BUS_NAME".len() as i32 * 9 + 14;
    assert!(
        long_svg.contains(&format!(
            "M 0 0 h 10 M 10 0 l 5 -9 h {expected_w} v 18 h -{expected_w} Z"
        )),
        "Signal flag must size dynamically to fit long net name:\n{long_svg}"
    );

    // 3. Diode variants (Standard, Zener, Schottky, LED)
    let diodes_source = "\
net GND
net IN
net N1
net N2
net N3
net N4
source V1 12V
diode D_STD 1N4148
diode D_ZEN 1N4733A
diode D_SCH 1N5819
diode D_LED LED_RED
resistor R1 1k
resistor R2 1k
resistor R3 1k
resistor R4 1k
connect V1.minus, R1.p2, R2.p2, R3.p2, R4.p2 to GND
connect V1.plus, D_STD.p1, D_ZEN.p1, D_SCH.p1, D_LED.p1 to IN
connect D_STD.p2, R1.p1 to N1
connect D_ZEN.p2, R2.p1 to N2
connect D_SCH.p2, R3.p1 to N3
connect D_LED.p2, R4.p1 to N4
";
    let diode_svg = schematic_svg::render_svg(&schematic(diodes_source));
    assert!(diode_svg.contains("class=\"diode-zener\""), "{diode_svg}");
    assert!(
        diode_svg.contains("class=\"diode-schottky\""),
        "{diode_svg}"
    );
    assert!(diode_svg.contains("class=\"diode-led\""), "{diode_svg}");

    // 4. Crossing bridge matches wire color/width and masks only the horizontal segment
    let crossing_source = "\
net GND
net A
net B
source V1 5V
source V2 3V
resistor R1 1k
resistor R2 1k
resistor R3 1k
resistor R4 1k
connect V1.minus, V2.minus, R3.p2, R4.p2 to GND
connect V1.plus, R1.p1, R4.p1 to A
connect V2.plus, R2.p1, R3.p1 to B
connect R1.p2 to B
connect R2.p2 to A
";
    let sch = schematic(crossing_source);
    let svg = schematic_svg::render_svg(&sch);
    if !sch.crossings.is_empty() {
        assert!(
            !svg.contains("r=\"5\" fill=\"#fff\""),
            "crossing bridge must not cut a circular gap in the vertical wire:\n{svg}"
        );
        assert!(
            svg.contains("stroke=\"#ffffff\" stroke-width=\"4\""),
            "crossing bridge must mask only the horizontal wire:\n{svg}"
        );
        assert!(
            svg.contains("stroke=\"#315f8a\" stroke-width=\"1.75\" stroke-linecap=\"round\""),
            "crossing hop arc must match wire style:\n{svg}"
        );
    }
}
