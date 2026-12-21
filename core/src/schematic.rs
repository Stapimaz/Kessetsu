use crate::component::{CatalogSymbol, PinFlow, PinSide, component_definition, through_pin};
use crate::graph::{NetId, NetlistGraph, format_spice_number};
use crate::ir::{
    BJTPolarity, CircuitIR, ComponentKind, ComponentParams, FETPolarity, IRComponent, JFETPolarity,
    ModelDefinition, SIUnit, SourceValue, Waveform,
};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

pub const SCHEMATIC_SCHEMA_VERSION: &str = "kessetsu.schematic.v3";

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    fn offset(self, dx: i32, dy: i32) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

impl Rect {
    fn contains(self, point: Point) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }

    fn overlaps(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }

    fn overlaps_interior(self, other: Self) -> bool {
        self.min.x < other.max.x
            && self.max.x > other.min.x
            && self.min.y < other.max.y
            && self.max.y > other.min.y
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Right,
    Down,
    Left,
    Up,
}

impl Orientation {
    fn rotate_point(self, point: Point) -> Point {
        match self {
            Self::Right => point,
            Self::Down => Point::new(-point.y, point.x),
            Self::Left => Point::new(-point.x, -point.y),
            Self::Up => Point::new(point.y, -point.x),
        }
    }

    fn rotate_side(self, side: PinSide) -> PinSide {
        let rotate_once = |value| match value {
            PinSide::Left => PinSide::Top,
            PinSide::Top => PinSide::Right,
            PinSide::Right => PinSide::Bottom,
            PinSide::Bottom => PinSide::Left,
        };
        match self {
            Self::Right => side,
            Self::Down => rotate_once(side),
            Self::Left => rotate_once(rotate_once(side)),
            Self::Up => rotate_once(rotate_once(rotate_once(side))),
        }
    }

    pub const fn degrees(self) -> i32 {
        match self {
            Self::Right => 0,
            Self::Down => 90,
            Self::Left => 180,
            Self::Up => 270,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PinRef {
    pub component: String,
    pub pin: String,
}

impl PinRef {
    fn new(component: impl Into<String>, pin: impl Into<String>) -> Self {
        Self {
            component: component.into(),
            pin: pin.into(),
        }
    }

    fn id(&self) -> String {
        format!("{}.{}", self.component, self.pin)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinAnchor {
    pub name: String,
    pub net: Option<NetId>,
    pub point: Point,
    pub escape: Point,
    pub side: PinSide,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchematicComponent {
    pub id: String,
    pub symbol: CatalogSymbol,
    pub variant: Option<String>,
    pub reference: String,
    pub value: Option<String>,
    pub model: Option<String>,
    pub model_metadata: Option<SchematicModelMetadata>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub instance_parameters: BTreeMap<String, String>,
    pub orientation: Orientation,
    pub mirrored_x: bool,
    pub origin: Point,
    pub bounds: Rect,
    pub pins: Vec<PinAnchor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchematicModelMetadata {
    pub source: String,
    pub license: String,
    pub version: String,
    pub content_hash: String,
    pub simulator: String,
    pub resource: Option<String>,
    pub entry: Option<String>,
    pub redistribution: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextRole {
    Reference,
    Value,
    Model,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAnchor {
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchematicText {
    pub id: String,
    pub component: String,
    pub role: TextRole,
    pub text: String,
    pub point: Point,
    /// Fine typographic adjustment in eighths of one schematic grid unit.
    #[serde(default)]
    pub offset_eighths: Point,
    pub anchor: TextAnchor,
    pub bounds: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetKind {
    Ground,
    Supply,
    Signal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchematicNet {
    pub id: NetId,
    pub name: String,
    pub kind: NetKind,
    pub pins: Vec<PinRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WireEndpoint {
    Pin { component: String, pin: String },
    Junction { id: String },
}

impl WireEndpoint {
    fn pin(reference: &PinRef) -> Self {
        Self::Pin {
            component: reference.component.clone(),
            pin: reference.pin.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchematicWire {
    pub id: String,
    pub net: NetId,
    pub start: WireEndpoint,
    pub end: WireEndpoint,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Junction {
    pub id: String,
    pub net: NetId,
    pub point: Point,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crossing {
    pub id: String,
    pub point: Point,
    pub nets: [NetId; 2],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetLabel {
    pub id: String,
    pub net: NetId,
    pub text: String,
    pub kind: NetKind,
    pub point: Point,
    pub side: PinSide,
    pub attached_to: PinRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectivityReport {
    pub verified: bool,
    pub expected_connected_pins: usize,
    pub represented_connected_pins: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityReport {
    pub passed: bool,
    pub symbol_collisions: usize,
    pub wire_symbol_collisions: usize,
    pub label_symbol_collisions: usize,
    pub detached_semantic_labels: usize,
    pub text_symbol_collisions: usize,
    pub text_wire_collisions: usize,
    pub text_text_collisions: usize,
    pub text_label_collisions: usize,
    pub detached_component_texts: usize,
    pub component_text_pair_violations: usize,
    pub crossings: usize,
    pub crossing_limit: usize,
    pub bends: usize,
    pub wire_length: usize,
    pub avoidable_wire_detour: usize,
    pub wire_detour_per_mille: usize,
    pub aligned_endpoint_wires: usize,
    pub direct_aligned_wires: usize,
    pub aligned_wire_coverage_per_mille: usize,
    pub local_signal_pins: usize,
    pub wired_local_signal_pins: usize,
    pub explicit_wire_coverage_per_mille: usize,
    pub global_signal_label_pins: usize,
    pub local_signal_label_pins: usize,
    pub flow_inversions: usize,
    pub content_width: usize,
    pub content_height: usize,
    pub aspect_ratio_milli: usize,
    pub occupied_area_per_mille: usize,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schematic {
    pub schema_version: String,
    pub components: Vec<SchematicComponent>,
    pub texts: Vec<SchematicText>,
    pub nets: Vec<SchematicNet>,
    pub wires: Vec<SchematicWire>,
    pub junctions: Vec<Junction>,
    pub crossings: Vec<Crossing>,
    pub labels: Vec<NetLabel>,
    pub bounds: Rect,
    pub connectivity: ConnectivityReport,
    pub quality: QualityReport,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchematicError {
    pub message: String,
}

impl std::fmt::Display for SchematicError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.message.fmt(formatter)
    }
}

impl std::error::Error for SchematicError {}

fn unit_suffix(unit: SIUnit) -> &'static str {
    match unit {
        SIUnit::Ohm => "Ω",
        SIUnit::Farad => "F",
        SIUnit::Henry => "H",
        SIUnit::Volt => "V",
        SIUnit::Ampere => "A",
        SIUnit::Hertz => "Hz",
        SIUnit::Second => "s",
        SIUnit::Watt => "W",
        SIUnit::Joule => "J",
        SIUnit::Ratio => "",
        SIUnit::Percent => "%",
        SIUnit::Degree => "°",
        SIUnit::Siemens => "S",
    }
}

fn quantity_label(value: f64, unit: SIUnit) -> String {
    if matches!(unit, SIUnit::Ratio | SIUnit::Percent | SIUnit::Degree) {
        return format!("{}{}", format_spice_number(value), unit_suffix(unit));
    }
    let magnitude = value.abs();
    let (scale, prefix) = if magnitude == 0.0 {
        (1.0, "")
    } else if magnitude >= 1e9 {
        (1e9, "G")
    } else if magnitude >= 1e6 {
        (1e6, "M")
    } else if magnitude >= 1e3 {
        (1e3, "k")
    } else if magnitude >= 1.0 {
        (1.0, "")
    } else if magnitude >= 1e-3 {
        (1e-3, "m")
    } else if magnitude >= 1e-6 {
        (1e-6, "µ")
    } else if magnitude >= 1e-9 {
        (1e-9, "n")
    } else {
        (1e-12, "p")
    };
    let scaled = value / scale;
    let precision = if scaled.abs() >= 100.0 {
        0
    } else if scaled.abs() >= 10.0 {
        1
    } else {
        2
    };
    let mut number = format!("{scaled:.precision$}");
    while number.contains('.') && number.ends_with('0') {
        number.pop();
    }
    if number.ends_with('.') {
        number.pop();
    }
    format!("{number} {prefix}{}", unit_suffix(unit))
}

fn waveform_label(waveform: &Waveform) -> String {
    match waveform {
        Waveform::Ac { amplitude, offset } => match offset {
            Some(dc) if dc.value.abs() >= f64::EPSILON => format!(
                "{} + AC {}",
                quantity_label(dc.value, dc.unit),
                quantity_label(amplitude.value, amplitude.unit)
            ),
            _ => format!("AC {}", quantity_label(amplitude.value, amplitude.unit)),
        },
        Waveform::Sine {
            offset,
            amplitude,
            frequency,
        }
        | Waveform::SineAc {
            offset,
            amplitude,
            frequency,
            ..
        } => {
            let amplitude = quantity_label(amplitude.value, amplitude.unit);
            let frequency = quantity_label(frequency.value, frequency.unit);
            if offset.value.abs() < f64::EPSILON {
                format!("{amplitude} · {frequency} sine")
            } else {
                format!(
                    "{amplitude} · {frequency} sine @ {}",
                    quantity_label(offset.value, offset.unit)
                )
            }
        }
        Waveform::Pulse { v1, v2, period, .. } => format!(
            "PULSE {} {} / {}",
            quantity_label(v1.value, v1.unit),
            quantity_label(v2.value, v2.unit),
            quantity_label(period.value, period.unit)
        ),
        Waveform::Exp {
            v1,
            v2,
            td1,
            tau1,
            td2,
            tau2,
        } => format!(
            "exp({}, {}, {}, {}, {}, {})",
            quantity_label(v1.value, v1.unit),
            quantity_label(v2.value, v2.unit),
            quantity_label(td1.value, td1.unit),
            quantity_label(tau1.value, tau1.unit),
            quantity_label(td2.value, td2.unit),
            quantity_label(tau2.value, tau2.unit)
        ),
        Waveform::PWL { points } => format!("PWL {} points", points.len()),
    }
}

fn component_labels(component: &IRComponent) -> (Option<String>, Option<String>, Option<String>) {
    let value = match &component.parameters {
        ComponentParams::TwoPinPassive { value } | ComponentParams::DependentSource { value } => {
            Some(quantity_label(value.value, value.unit))
        }
        ComponentParams::VoltageSource { value } | ComponentParams::CurrentSource { value } => {
            Some(match value {
                SourceValue::Dc(quantity) => quantity_label(quantity.value, quantity.unit),
                SourceValue::Waveform(waveform) => waveform_label(waveform),
            })
        }
        ComponentParams::ModulePort { module_name, .. } => Some(module_name.clone()),
        _ => None,
    };
    let model = component
        .model
        .as_ref()
        .map(|model| model.name.clone())
        .or_else(|| match &component.parameters {
            ComponentParams::JFETParams { model } => Some(model.clone()),
            _ => None,
        });
    let variant = match component.kind {
        ComponentKind::BJT(BJTPolarity::NPN) => Some("npn".to_string()),
        ComponentKind::BJT(BJTPolarity::PNP) => Some("pnp".to_string()),
        ComponentKind::MOSFET(FETPolarity::NMOS) => Some("nmos".to_string()),
        ComponentKind::MOSFET(FETPolarity::PMOS) => Some("pmos".to_string()),
        ComponentKind::JFET(JFETPolarity::NJF) => Some("njf".to_string()),
        ComponentKind::JFET(JFETPolarity::PJF) => Some("pjf".to_string()),
        ComponentKind::ExternalDevice(crate::ir::ExternalDeviceFamily::Comparator) => {
            Some("comparator".to_string())
        }
        ComponentKind::ExternalDevice(crate::ir::ExternalDeviceFamily::TwoTerminal) => {
            Some("two_terminal".to_string())
        }
        _ => None,
    };
    (value, model, variant)
}

fn side_vector(side: PinSide) -> (i32, i32) {
    match side {
        PinSide::Left => (-1, 0),
        PinSide::Right => (1, 0),
        PinSide::Top => (0, -1),
        PinSide::Bottom => (0, 1),
    }
}

/// A supply net without a supply name has no rail marker and is drawn with wires.
fn is_wired_rail(net: NetId, graph: &NetlistGraph, supplies: &BTreeSet<NetId>) -> bool {
    supplies.contains(&net) && !is_supply_name(&graph.get_net_name(net))
}

fn powers_wired_rail(
    component: &IRComponent,
    graph: &NetlistGraph,
    supplies: &BTreeSet<NetId>,
) -> bool {
    ["plus", "minus"]
        .into_iter()
        .filter_map(|pin| graph.get_net(&component.id, pin))
        .any(|net| is_wired_rail(net, graph, supplies))
}

/// Stand a two-pin passive on a wired rail upright with the rail end on top.
fn wired_rail_orientation(
    component: &IRComponent,
    graph: &NetlistGraph,
    supplies: &BTreeSet<NetId>,
) -> Option<Orientation> {
    if !is_two_pin_passive(&component.kind) {
        return None;
    }
    let p1 = graph.get_net(&component.id, "p1")?;
    let p2 = graph.get_net(&component.id, "p2")?;
    if is_wired_rail(p1, graph, supplies) && p2 != NetId::GROUND {
        Some(Orientation::Down)
    } else if is_wired_rail(p2, graph, supplies) && p1 != NetId::GROUND {
        Some(Orientation::Up)
    } else {
        None
    }
}

fn orientation_for(component: &IRComponent, graph: &NetlistGraph) -> Orientation {
    if matches!(
        component.kind,
        ComponentKind::VoltageSource | ComponentKind::CurrentSource
    ) {
        return Orientation::Down;
    }
    // Turn the switched path into a left-to-right signal path along the top
    // (p1 left, p2 right) with the control pins below it.
    if component.kind == ComponentKind::Switch {
        return Orientation::Up;
    }
    if matches!(
        component.kind,
        ComponentKind::Resistor
            | ComponentKind::Capacitor
            | ComponentKind::Inductor
            | ComponentKind::Diode
    ) {
        let p1 = graph.get_net(&component.id, "p1");
        let p2 = graph.get_net(&component.id, "p2");
        if p2 == Some(NetId::GROUND) {
            return Orientation::Down;
        }
        if p1 == Some(NetId::GROUND) {
            return Orientation::Up;
        }
        if p1.is_some_and(|net| is_supply_name(&graph.get_net_name(net))) {
            return if supply_points_down(&graph.get_net_name(p1.unwrap())) {
                Orientation::Up
            } else {
                Orientation::Down
            };
        }
        if p2.is_some_and(|net| is_supply_name(&graph.get_net_name(net))) {
            return if supply_points_down(&graph.get_net_name(p2.unwrap())) {
                Orientation::Down
            } else {
                Orientation::Up
            };
        }
    }
    Orientation::Right
}

fn transform_local_point(
    point: Point,
    width: i32,
    orientation: Orientation,
    mirrored_x: bool,
) -> Point {
    let point = if mirrored_x {
        Point::new(width - point.x, point.y)
    } else {
        point
    };
    orientation.rotate_point(point)
}

fn transform_local_side(side: PinSide, orientation: Orientation, mirrored_x: bool) -> PinSide {
    let side = if mirrored_x {
        match side {
            PinSide::Left => PinSide::Right,
            PinSide::Right => PinSide::Left,
            other => other,
        }
    } else {
        side
    };
    orientation.rotate_side(side)
}

fn local_bounds(component: &IRComponent, orientation: Orientation, mirrored_x: bool) -> Rect {
    let definition = component_definition(&component.kind);
    let mut points = vec![
        transform_local_point(Point::new(0, 0), definition.width, orientation, mirrored_x),
        transform_local_point(
            Point::new(definition.width, 0),
            definition.width,
            orientation,
            mirrored_x,
        ),
        transform_local_point(
            Point::new(0, definition.height),
            definition.width,
            orientation,
            mirrored_x,
        ),
        transform_local_point(
            Point::new(definition.width, definition.height),
            definition.width,
            orientation,
            mirrored_x,
        ),
    ];
    points.extend(definition.pins.iter().map(|pin| {
        transform_local_point(
            Point::new(pin.x, pin.y),
            definition.width,
            orientation,
            mirrored_x,
        )
    }));
    Rect {
        min: Point::new(
            points.iter().map(|point| point.x).min().unwrap_or(0),
            points.iter().map(|point| point.y).min().unwrap_or(0),
        ),
        max: Point::new(
            points.iter().map(|point| point.x).max().unwrap_or(0),
            points.iter().map(|point| point.y).max().unwrap_or(0),
        ),
    }
}

fn is_supply_name(name: &str) -> bool {
    matches!(
        name.to_ascii_uppercase().as_str(),
        "VCC" | "VDD" | "VEE" | "VSS" | "+V" | "-V"
    )
}

pub(crate) fn supply_points_down(name: &str) -> bool {
    matches!(name.to_ascii_uppercase().as_str(), "VEE" | "VSS" | "-V")
}

/// A supply marker normally touches an outward rail pin. For other pin sides,
/// give its arrow and caption an outward lead so neither enters the symbol.
pub(crate) fn supply_marker_anchor(label: &NetLabel) -> Point {
    match (label.side, supply_points_down(&label.text)) {
        (PinSide::Top, false) | (PinSide::Bottom, true) => label.point,
        (PinSide::Top, true) => label.point.offset(0, -2),
        (PinSide::Bottom, false) => label.point.offset(0, 2),
        (PinSide::Left, _) => label.point.offset(-2, 0),
        (PinSide::Right, _) => label.point.offset(2, 0),
    }
}

fn supply_nets(circuit: &CircuitIR, graph: &NetlistGraph) -> BTreeSet<NetId> {
    let mut result = BTreeSet::new();
    for component in &circuit.components {
        for pin in component_definition(&component.kind).pins {
            if let Some(net) = graph.get_net(&component.id, pin.name)
                && net != NetId::GROUND
                && (pin.flow == PinFlow::Power || is_supply_name(&graph.get_net_name(net)))
            {
                result.insert(net);
            }
        }
    }
    // An unnamed rail: a grounded DC voltage source feeding two or more other
    // pins (for example the collector and bias resistors of a transistor stage).
    for source in &circuit.components {
        if !matches!(
            source.parameters,
            ComponentParams::VoltageSource {
                value: SourceValue::Dc(_)
            }
        ) {
            continue;
        }
        let plus = graph.get_net(&source.id, "plus");
        let minus = graph.get_net(&source.id, "minus");
        let rail = match (plus, minus) {
            (Some(rail), Some(NetId::GROUND)) | (Some(NetId::GROUND), Some(rail))
                if rail != NetId::GROUND =>
            {
                rail
            }
            _ => continue,
        };
        let fed_pins = circuit
            .components
            .iter()
            .filter(|component| component.id != source.id)
            .map(|component| {
                component_definition(&component.kind)
                    .pins
                    .iter()
                    .filter(|pin| graph.get_net(&component.id, pin.name) == Some(rail))
                    .count()
            })
            .sum::<usize>();
        // A user-named net stays a signal unless its name is a supply name.
        if fed_pins >= 2 && !is_explicit_name(circuit, &graph.get_net_name(rail)) {
            result.insert(rail);
        }
    }
    result
}

#[derive(Debug)]
struct FlowAnalysis {
    component_ranks: BTreeMap<String, usize>,
}

fn flow_analysis(
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    supplies: &BTreeSet<NetId>,
) -> FlowAnalysis {
    let mut net_pins: BTreeMap<NetId, Vec<PinRef>> = BTreeMap::new();
    for component in &circuit.components {
        for pin in component_definition(&component.kind).pins {
            if let Some(net) = graph.get_net(&component.id, pin.name) {
                net_pins
                    .entry(net)
                    .or_default()
                    .push(PinRef::new(&component.id, pin.name));
            }
        }
    }
    for pins in net_pins.values_mut() {
        pins.sort();
    }

    let waveform_sources: Vec<_> = circuit
        .components
        .iter()
        .filter(|component| {
            matches!(
                component.parameters,
                ComponentParams::VoltageSource {
                    value: SourceValue::Waveform(_)
                } | ComponentParams::CurrentSource {
                    value: SourceValue::Waveform(_)
                }
            )
        })
        .map(|component| component.id.clone())
        .collect();
    let all_sources: Vec<_> = circuit
        .components
        .iter()
        .filter(|component| {
            matches!(
                component.kind,
                ComponentKind::VoltageSource | ComponentKind::CurrentSource
            )
        })
        .map(|component| component.id.clone())
        .collect();
    let non_supply_sources: Vec<_> = all_sources
        .iter()
        .filter(|component_id| {
            graph
                .get_net(component_id, "plus")
                .is_some_and(|net| net != NetId::GROUND && !supplies.contains(&net))
        })
        .cloned()
        .collect();
    let traversal_sources = if !waveform_sources.is_empty() {
        waveform_sources
    } else if !non_supply_sources.is_empty() {
        non_supply_sources
    } else {
        all_sources.clone()
    };

    let by_id: BTreeMap<_, _> = circuit
        .components
        .iter()
        .map(|component| (component.id.clone(), component))
        .collect();
    let mut component_ranks = BTreeMap::new();
    let mut net_ranks = BTreeMap::new();
    let mut queue = VecDeque::new();
    for source in traversal_sources {
        component_ranks.insert(source.clone(), 0);
        if let Some(net) = graph.get_net(&source, "plus")
            && net != NetId::GROUND
            && !supplies.contains(&net)
        {
            net_ranks.entry(net).or_insert(1);
            queue.push_back((net, 1));
        }
    }

    while let Some((net, net_rank)) = queue.pop_front() {
        let Some(pins) = net_pins.get(&net) else {
            continue;
        };
        for pin_ref in pins {
            let component = by_id[&pin_ref.component];
            let definition = component_definition(&component.kind);
            let Some(pin) = definition
                .pins
                .iter()
                .find(|candidate| candidate.name == pin_ref.pin)
            else {
                continue;
            };
            if matches!(
                pin.flow,
                PinFlow::Power | PinFlow::Reference | PinFlow::Output
            ) {
                continue;
            }
            if !component_ranks.contains_key(&component.id) {
                component_ranks.insert(component.id.clone(), net_rank);
            }
            let exit_pins: Vec<&str> = match (&component.kind, pin.name) {
                (ComponentKind::BJT(_), "b") => vec!["c", "e"],
                (ComponentKind::MOSFET(_) | ComponentKind::JFET(_), "g") => vec!["d", "s"],
                _ => through_pin(&component.kind, pin.name).into_iter().collect(),
            };
            for exit_pin in exit_pins {
                let Some(exit_net) = graph.get_net(&component.id, exit_pin) else {
                    continue;
                };
                if exit_net == NetId::GROUND || supplies.contains(&exit_net) {
                    continue;
                }
                let next_rank = net_rank + 1;
                if net_ranks
                    .get(&exit_net)
                    .is_none_or(|existing| next_rank < *existing)
                {
                    net_ranks.insert(exit_net, next_rank);
                    queue.push_back((exit_net, next_rank));
                }
            }
        }
    }

    for source in all_sources {
        component_ranks.entry(source).or_insert(0);
    }
    let fallback_rank = component_ranks.values().copied().max().unwrap_or(0) + 1;
    for component in &circuit.components {
        if !component_ranks.contains_key(&component.id) {
            let rank = component_definition(&component.kind)
                .pins
                .iter()
                .filter_map(|pin| graph.get_net(&component.id, pin.name))
                .filter_map(|net| net_ranks.get(&net).copied())
                .min()
                .unwrap_or(fallback_rank);
            component_ranks.insert(component.id.clone(), rank);
        }
    }
    FlowAnalysis { component_ranks }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PlacementLane {
    Upper,
    Main,
    Lower,
    PowerBlock,
}

fn is_two_pin_passive(kind: &ComponentKind) -> bool {
    matches!(
        kind,
        ComponentKind::Resistor
            | ComponentKind::Capacitor
            | ComponentKind::Inductor
            | ComponentKind::Diode
    )
}

fn component_nets(component: &IRComponent, graph: &NetlistGraph) -> BTreeSet<NetId> {
    component_definition(&component.kind)
        .pins
        .iter()
        .filter_map(|pin| graph.get_net(&component.id, pin.name))
        .collect()
}

fn is_feedback_passive(component: &IRComponent, circuit: &CircuitIR, graph: &NetlistGraph) -> bool {
    if !is_two_pin_passive(&component.kind) {
        return false;
    }
    let passive_nets = component_nets(component, graph);
    if passive_nets.contains(&NetId::GROUND) {
        return false;
    }
    circuit.components.iter().any(|active| {
        if active.id == component.id {
            return false;
        }
        let definition = component_definition(&active.kind);
        let input_nets: BTreeSet<_> = definition
            .pins
            .iter()
            .filter(|pin| pin.flow == PinFlow::Input)
            .filter_map(|pin| graph.get_net(&active.id, pin.name))
            .collect();
        let output_nets: BTreeSet<_> = definition
            .pins
            .iter()
            .filter(|pin| pin.flow == PinFlow::Output)
            .filter_map(|pin| graph.get_net(&active.id, pin.name))
            .collect();
        passive_nets.iter().any(|net| input_nets.contains(net))
            && passive_nets.iter().any(|net| output_nets.contains(net))
    })
}

fn feedback_owner<'a>(
    component: &IRComponent,
    circuit: &'a CircuitIR,
    graph: &NetlistGraph,
) -> Option<&'a IRComponent> {
    if !is_two_pin_passive(&component.kind) {
        return None;
    }
    let passive_nets = component_nets(component, graph);
    if passive_nets.contains(&NetId::GROUND) {
        return None;
    }
    circuit.components.iter().find(|active| {
        let definition = component_definition(&active.kind);
        let input_nets: BTreeSet<_> = definition
            .pins
            .iter()
            .filter(|pin| pin.flow == PinFlow::Input)
            .filter_map(|pin| graph.get_net(&active.id, pin.name))
            .collect();
        let output_nets: BTreeSet<_> = definition
            .pins
            .iter()
            .filter(|pin| pin.flow == PinFlow::Output)
            .filter_map(|pin| graph.get_net(&active.id, pin.name))
            .collect();
        passive_nets.iter().any(|net| input_nets.contains(net))
            && passive_nets.iter().any(|net| output_nets.contains(net))
    })
}

fn feedback_orientation(
    component: &IRComponent,
    circuit: &CircuitIR,
    graph: &NetlistGraph,
) -> Option<Orientation> {
    let owner = feedback_owner(component, circuit, graph)?;
    let definition = component_definition(&owner.kind);
    let input_nets: BTreeSet<_> = definition
        .pins
        .iter()
        .filter(|pin| pin.flow == PinFlow::Input)
        .filter_map(|pin| graph.get_net(&owner.id, pin.name))
        .collect();
    let output_nets: BTreeSet<_> = definition
        .pins
        .iter()
        .filter(|pin| pin.flow == PinFlow::Output)
        .filter_map(|pin| graph.get_net(&owner.id, pin.name))
        .collect();
    let p1 = graph.get_net(&component.id, "p1")?;
    let p2 = graph.get_net(&component.id, "p2")?;
    if input_nets.contains(&p1) && output_nets.contains(&p2) {
        Some(Orientation::Right)
    } else if output_nets.contains(&p1) && input_nets.contains(&p2) {
        Some(Orientation::Left)
    } else {
        None
    }
}

/// Keep an amplifier's feedback network directly under its stage: feedback
/// passives first, then grounded passives on the feedback node, then the rest
/// (for example a load on the previous stage's output that shares the rank).
fn feedback_group_order(component: &IRComponent, circuit: &CircuitIR, graph: &NetlistGraph) -> u8 {
    if feedback_owner(component, circuit, graph).is_some() {
        return 0;
    }
    let nets = component_nets(component, graph);
    if !is_two_pin_passive(&component.kind) || !nets.contains(&NetId::GROUND) {
        return 2;
    }
    let on_feedback_node = circuit.components.iter().any(|candidate| {
        candidate.id != component.id
            && feedback_owner(candidate, circuit, graph).is_some_and(|owner| {
                component_definition(&owner.kind)
                    .pins
                    .iter()
                    .filter(|pin| pin.flow == PinFlow::Input)
                    .filter_map(|pin| graph.get_net(&owner.id, pin.name))
                    .any(|net| {
                        nets.contains(&net) && component_nets(candidate, graph).contains(&net)
                    })
            })
    });
    if on_feedback_node { 1 } else { 2 }
}

fn connected_pin_count(circuit: &CircuitIR, graph: &NetlistGraph, net: NetId) -> usize {
    circuit
        .components
        .iter()
        .map(|component| {
            component_definition(&component.kind)
                .pins
                .iter()
                .filter(|pin| graph.get_net(&component.id, pin.name) == Some(net))
                .count()
        })
        .sum()
}

fn effective_placement_rank(
    component: &IRComponent,
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    ranks: &BTreeMap<String, usize>,
) -> usize {
    if let Some(owner) = feedback_owner(component, circuit, graph) {
        return ranks[&owner.id];
    }
    let nets = component_nets(component, graph);
    if is_two_pin_passive(&component.kind)
        && nets.contains(&NetId::GROUND)
        && let Some(signal_net) = nets.into_iter().find(|net| *net != NetId::GROUND)
        && connected_pin_count(circuit, graph, signal_net) <= 3
        && let Some(owner) = circuit.components.iter().find(|candidate| {
            component_definition(&candidate.kind)
                .pins
                .iter()
                .filter(|pin| pin.flow == PinFlow::Input)
                .any(|pin| graph.get_net(&candidate.id, pin.name) == Some(signal_net))
        })
    {
        return ranks[&owner.id];
    }
    ranks[&component.id]
}

fn placement_lane(
    component: &IRComponent,
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    supplies: &BTreeSet<NetId>,
) -> PlacementLane {
    if matches!(
        component.parameters,
        ComponentParams::VoltageSource {
            value: SourceValue::Dc(_)
        } | ComponentParams::CurrentSource {
            value: SourceValue::Dc(_)
        }
    ) && ["plus", "minus"]
        .into_iter()
        .filter_map(|pin| graph.get_net(&component.id, pin))
        .any(|net| supplies.contains(&net))
    {
        return PlacementLane::PowerBlock;
    }
    if is_feedback_passive(component, circuit, graph) {
        return PlacementLane::Lower;
    }
    let nets = component_nets(component, graph);
    if is_two_pin_passive(&component.kind) && nets.iter().any(|net| supplies.contains(net)) {
        return if nets
            .iter()
            .any(|net| supply_points_down(&graph.get_net_name(*net)))
        {
            PlacementLane::Lower
        } else {
            PlacementLane::Upper
        };
    }
    if nets.contains(&NetId::GROUND)
        && (is_two_pin_passive(&component.kind)
            || matches!(component.kind, ComponentKind::CurrentSource))
    {
        return PlacementLane::Lower;
    }
    PlacementLane::Main
}

fn placed_component(
    component: &IRComponent,
    graph: &NetlistGraph,
    orientation: Orientation,
    desired: Point,
) -> SchematicComponent {
    placed_component_mirrored(component, graph, orientation, false, desired)
}

fn placed_component_mirrored(
    component: &IRComponent,
    graph: &NetlistGraph,
    orientation: Orientation,
    mirrored_x: bool,
    desired: Point,
) -> SchematicComponent {
    let local = local_bounds(component, orientation, mirrored_x);
    let origin = Point::new(desired.x - local.min.x, desired.y - local.min.y);
    let bounds = Rect {
        min: desired,
        max: Point::new(
            desired.x + local.max.x - local.min.x,
            desired.y + local.max.y - local.min.y,
        ),
    };
    let definition = component_definition(&component.kind);
    let pins = definition
        .pins
        .iter()
        .filter(|pin| {
            !(matches!(component.kind, ComponentKind::MOSFET(_))
                && pin.name == "b"
                && graph.get_net(&component.id, "b").is_none())
        })
        .map(|pin| {
            let point = transform_local_point(
                Point::new(pin.x, pin.y),
                definition.width,
                orientation,
                mirrored_x,
            )
            .offset(origin.x, origin.y);
            let side = transform_local_side(pin.side, orientation, mirrored_x);
            let (dx, dy) = side_vector(side);
            PinAnchor {
                name: pin.name.to_string(),
                net: graph.get_net(&component.id, pin.name),
                point,
                escape: point.offset(dx, dy),
                side,
            }
        })
        .collect();
    let (value, model, variant) = component_labels(component);
    let model_metadata = component.model.as_ref().map(|model| {
        let (resource, entry, redistribution) = match &model.definition {
            ModelDefinition::ExternalSubcircuit { metadata } => (
                Some(metadata.resource.clone()),
                Some(metadata.entry.clone()),
                Some(match metadata.redistribution {
                    crate::ir::RedistributionPolicy::Permitted => "permitted".to_string(),
                    crate::ir::RedistributionPolicy::Prohibited => "prohibited".to_string(),
                }),
            ),
            _ => (None, None, None),
        };
        SchematicModelMetadata {
            source: model.provenance.source.clone(),
            license: model.provenance.license.clone(),
            version: model.provenance.version.clone(),
            content_hash: model.provenance.content_hash.clone(),
            simulator: model.provenance.simulator.clone(),
            resource,
            entry,
            redistribution,
        }
    });
    SchematicComponent {
        id: component.id.clone(),
        symbol: definition.symbol,
        variant,
        reference: component.id.clone(),
        value,
        model,
        model_metadata,
        instance_parameters: component
            .instance_parameters
            .iter()
            .map(|(name, value)| (name.clone(), format_spice_number(value.value)))
            .collect(),
        orientation,
        mirrored_x,
        origin,
        bounds,
        pins,
    }
}

fn translate_component(component: &mut SchematicComponent, dx: i32, dy: i32) {
    component.origin = component.origin.offset(dx, dy);
    component.bounds = Rect {
        min: component.bounds.min.offset(dx, dy),
        max: component.bounds.max.offset(dx, dy),
    };
    for pin in &mut component.pins {
        pin.point = pin.point.offset(dx, dy);
        pin.escape = pin.escape.offset(dx, dy);
    }
}

fn align_grounded_output_loads(
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    components: &mut [SchematicComponent],
) {
    let mut alignments = Vec::new();
    for load in &circuit.components {
        if !is_two_pin_passive(&load.kind) {
            continue;
        }
        let Some(signal_net) = component_nets(load, graph)
            .into_iter()
            .find(|net| *net != NetId::GROUND)
        else {
            continue;
        };
        if !component_nets(load, graph).contains(&NetId::GROUND)
            || connected_pin_count(circuit, graph, signal_net) > 3
        {
            continue;
        }

        let drivers: Vec<_> = circuit
            .components
            .iter()
            .flat_map(|component| {
                component_definition(&component.kind)
                    .pins
                    .iter()
                    .filter(|pin| pin.flow == PinFlow::Output)
                    .filter_map(move |pin| {
                        (graph.get_net(&component.id, pin.name) == Some(signal_net))
                            .then_some((component.id.as_str(), pin.name))
                    })
            })
            .collect();
        if drivers.len() != 1 {
            continue;
        }
        let Some(driver) = circuit
            .components
            .iter()
            .find(|component| component.id == drivers[0].0)
        else {
            continue;
        };
        let is_direct_follower = component_definition(&driver.kind)
            .pins
            .iter()
            .filter(|pin| pin.flow == PinFlow::Input)
            .any(|pin| graph.get_net(&driver.id, pin.name) == Some(signal_net));
        if !is_direct_follower {
            continue;
        }
        let Some(load_pin) = component_definition(&load.kind)
            .pins
            .iter()
            .find(|pin| graph.get_net(&load.id, pin.name) == Some(signal_net))
        else {
            continue;
        };
        let Some(driver_x) = components
            .iter()
            .find(|component| component.id == drivers[0].0)
            .and_then(|component| component.pins.iter().find(|pin| pin.name == drivers[0].1))
            .map(|pin| pin.point.x)
        else {
            continue;
        };
        let Some(load_x) = components
            .iter()
            .find(|component| component.id == load.id)
            .and_then(|component| component.pins.iter().find(|pin| pin.name == load_pin.name))
            .map(|pin| pin.point.x)
        else {
            continue;
        };
        alignments.push((load.id.as_str(), driver_x - load_x));
    }

    for (load_id, dx) in alignments {
        if dx == 0 {
            continue;
        }
        let Some(index) = components
            .iter()
            .position(|component| component.id == load_id)
        else {
            continue;
        };
        let shifted = Rect {
            min: components[index].bounds.min.offset(dx, 0),
            max: components[index].bounds.max.offset(dx, 0),
        };
        if components.iter().enumerate().any(|(other_index, other)| {
            other_index != index && shifted.overlaps_interior(other.bounds)
        }) {
            continue;
        }
        translate_component(&mut components[index], dx, 0);
    }
}

fn text_width_units(text: &str) -> i32 {
    i32::try_from(text.chars().count())
        .unwrap_or(i32::MAX / 4)
        .saturating_add(2)
        / 3
}

fn text_bounds(point: Point, anchor: TextAnchor, text: &str) -> Rect {
    let width = text_width_units(text).max(1);
    let (min_x, max_x) = match anchor {
        TextAnchor::Start => (point.x, point.x.saturating_add(width)),
        TextAnchor::Middle => {
            let left = width / 2;
            (
                point.x.saturating_sub(left),
                point.x.saturating_add(width - left),
            )
        }
        TextAnchor::End => (point.x.saturating_sub(width), point.x),
    };
    Rect {
        min: Point::new(min_x, point.y.saturating_sub(1)),
        max: Point::new(max_x, point.y),
    }
}

fn text_candidate(point: Point, anchor: TextAnchor) -> (Point, TextAnchor) {
    (point, anchor)
}

fn component_text_candidates(
    component: &SchematicComponent,
    role: TextRole,
) -> Vec<(Point, TextAnchor)> {
    let bounds = component.bounds;
    let center_x = (bounds.min.x + bounds.max.x) / 2;
    let center_y = (bounds.min.y + bounds.max.y) / 2;
    let vertical = matches!(component.orientation, Orientation::Down | Orientation::Up);
    let mut candidates = match (component.symbol, role, vertical) {
        (CatalogSymbol::VoltageSource | CatalogSymbol::CurrentSource, TextRole::Reference, _) => {
            vec![
                text_candidate(Point::new(bounds.min.x - 1, center_y), TextAnchor::End),
                text_candidate(Point::new(center_x, bounds.min.y - 1), TextAnchor::Middle),
            ]
        }
        (CatalogSymbol::VoltageSource | CatalogSymbol::CurrentSource, TextRole::Value, _) => vec![
            text_candidate(Point::new(bounds.max.x + 1, center_y), TextAnchor::Start),
            text_candidate(Point::new(center_x, bounds.max.y + 2), TextAnchor::Middle),
        ],
        (CatalogSymbol::OpAmp, TextRole::Reference, _) => vec![
            text_candidate(
                Point::new(bounds.max.x, bounds.min.y - 1),
                TextAnchor::Middle,
            ),
            text_candidate(
                Point::new(bounds.max.x + 1, bounds.min.y),
                TextAnchor::Start,
            ),
        ],
        (CatalogSymbol::Bjt | CatalogSymbol::Mosfet, TextRole::Reference, _) => {
            let near = if component.mirrored_x {
                text_candidate(
                    Point::new(bounds.max.x + 1, bounds.min.y - 1),
                    TextAnchor::Start,
                )
            } else {
                text_candidate(
                    Point::new(bounds.min.x - 1, bounds.min.y - 1),
                    TextAnchor::End,
                )
            };
            let far = if component.mirrored_x {
                text_candidate(
                    Point::new(bounds.min.x - 1, bounds.min.y - 1),
                    TextAnchor::End,
                )
            } else {
                text_candidate(
                    Point::new(bounds.max.x + 1, bounds.min.y - 1),
                    TextAnchor::Start,
                )
            };
            vec![
                near,
                far,
                text_candidate(Point::new(center_x, bounds.min.y - 2), TextAnchor::Middle),
            ]
        }
        (CatalogSymbol::Bjt | CatalogSymbol::Mosfet, TextRole::Model, _) => vec![
            text_candidate(Point::new(bounds.min.x - 1, bounds.max.y), TextAnchor::End),
            text_candidate(
                Point::new(bounds.max.x + 1, bounds.max.y),
                TextAnchor::Start,
            ),
        ],
        (_, TextRole::Reference, true) => vec![
            text_candidate(Point::new(bounds.min.x - 1, center_y), TextAnchor::End),
            text_candidate(Point::new(bounds.max.x + 1, center_y), TextAnchor::Start),
        ],
        (_, TextRole::Value | TextRole::Model, true) => vec![
            text_candidate(
                Point::new(bounds.max.x + 1, center_y + 1),
                TextAnchor::Start,
            ),
            text_candidate(Point::new(bounds.min.x - 1, center_y + 1), TextAnchor::End),
        ],
        (_, TextRole::Reference, false) => vec![
            text_candidate(Point::new(center_x, bounds.min.y - 1), TextAnchor::Middle),
            text_candidate(Point::new(center_x, bounds.min.y - 2), TextAnchor::Middle),
            text_candidate(Point::new(center_x, bounds.max.y + 2), TextAnchor::Middle),
            text_candidate(Point::new(bounds.min.x - 1, center_y), TextAnchor::End),
            text_candidate(Point::new(bounds.max.x + 1, center_y), TextAnchor::Start),
        ],
        (_, TextRole::Value | TextRole::Model, false) => vec![
            text_candidate(Point::new(center_x, bounds.max.y + 2), TextAnchor::Middle),
            text_candidate(Point::new(center_x, bounds.max.y + 3), TextAnchor::Middle),
            text_candidate(Point::new(center_x, bounds.min.y - 2), TextAnchor::Middle),
            text_candidate(Point::new(center_x, bounds.min.y - 3), TextAnchor::Middle),
            text_candidate(Point::new(bounds.max.x + 1, center_y), TextAnchor::Start),
            text_candidate(Point::new(bounds.min.x - 1, center_y), TextAnchor::End),
            text_candidate(Point::new(bounds.min.x - 1, center_y - 1), TextAnchor::End),
            text_candidate(Point::new(bounds.min.x - 1, center_y + 1), TextAnchor::End),
            text_candidate(
                Point::new(bounds.max.x + 1, center_y - 1),
                TextAnchor::Start,
            ),
            text_candidate(
                Point::new(bounds.max.x + 1, center_y + 1),
                TextAnchor::Start,
            ),
        ],
    };
    candidates.extend([
        text_candidate(Point::new(center_x, bounds.min.y - 2), TextAnchor::Middle),
        text_candidate(Point::new(center_x, bounds.min.y - 3), TextAnchor::Middle),
        text_candidate(Point::new(center_x, bounds.max.y + 3), TextAnchor::Middle),
        text_candidate(Point::new(center_x, bounds.max.y + 4), TextAnchor::Middle),
        text_candidate(Point::new(bounds.min.x - 2, center_y), TextAnchor::End),
        text_candidate(Point::new(bounds.min.x - 2, center_y - 2), TextAnchor::End),
        text_candidate(Point::new(bounds.min.x - 2, center_y + 2), TextAnchor::End),
        text_candidate(Point::new(bounds.min.x - 2, center_y + 4), TextAnchor::End),
        text_candidate(Point::new(bounds.max.x + 2, center_y), TextAnchor::Start),
        text_candidate(
            Point::new(bounds.max.x + 2, center_y - 2),
            TextAnchor::Start,
        ),
        text_candidate(
            Point::new(bounds.max.x + 2, center_y + 2),
            TextAnchor::Start,
        ),
        text_candidate(
            Point::new(bounds.max.x + 2, center_y + 4),
            TextAnchor::Start,
        ),
    ]);
    candidates
}

fn overlap_penalty(bounds: Rect, obstacles: &[Rect]) -> usize {
    obstacles
        .iter()
        .filter(|obstacle| bounds.overlaps_interior(**obstacle))
        .count()
}

fn path_crosses_text_interior(bounds: Rect, wire: &SchematicWire) -> bool {
    points_on_path(&wire.points).into_iter().any(|point| {
        point.x > bounds.min.x
            && point.x < bounds.max.x
            && point.y > bounds.min.y
            && point.y <= bounds.max.y
    })
}

fn text_horizontal_side(bounds: Rect, component: Rect) -> i8 {
    if bounds.max.x <= component.min.x {
        -1
    } else if bounds.min.x >= component.max.x {
        1
    } else {
        0
    }
}

struct TextPlacementContext<'a> {
    components: &'a [SchematicComponent],
    component_obstacles: &'a [Rect],
    label_obstacles: &'a [Rect],
    placed_obstacles: &'a [Rect],
    wires: &'a [SchematicWire],
}

fn text_candidate_penalty(
    bounds: Rect,
    point: Point,
    component: &SchematicComponent,
    context: &TextPlacementContext<'_>,
    index: usize,
) -> usize {
    let vertical_passive =
        matches!(
            component.symbol,
            CatalogSymbol::Resistor
                | CatalogSymbol::Capacitor
                | CatalogSymbol::Inductor
                | CatalogSymbol::Diode
        ) && matches!(component.orientation, Orientation::Down | Orientation::Up);
    let candidate_side = text_horizontal_side(bounds, component.bounds);
    let component_center_x = (component.bounds.min.x + component.bounds.max.x) / 2;
    let component_center_y = (component.bounds.min.y + component.bounds.max.y) / 2;
    let local_side_crowding = if vertical_passive && candidate_side != 0 {
        context
            .components
            .iter()
            .filter(|other| other.id != component.id)
            .filter(|other| {
                let other_center_x = (other.bounds.min.x + other.bounds.max.x) / 2;
                let other_center_y = (other.bounds.min.y + other.bounds.max.y) / 2;
                (other_center_y - component_center_y).abs() <= 2
                    && if candidate_side < 0 {
                        other_center_x < component_center_x
                    } else {
                        other_center_x > component_center_x
                    }
            })
            .count()
            * 250
    } else {
        0
    };
    let proximity = usize::try_from(
        (point.x - component_center_x).abs() + (point.y - component_center_y).abs(),
    )
    .unwrap_or(usize::MAX / 8)
        * 8;
    overlap_penalty(bounds, context.component_obstacles) * 20_000
        + overlap_penalty(bounds, context.label_obstacles) * 20_000
        + overlap_penalty(bounds, context.placed_obstacles) * 20_000
        + context
            .wires
            .iter()
            .filter(|wire| path_crosses_text_interior(bounds, wire))
            .count()
            * 20_000
        + local_side_crowding
        + proximity
        + index
}

fn text_pair_style_penalty(
    component: &SchematicComponent,
    reference: Rect,
    reference_point: Point,
    secondary: Rect,
    secondary_point: Point,
) -> usize {
    let passive = matches!(
        component.symbol,
        CatalogSymbol::Resistor
            | CatalogSymbol::Capacitor
            | CatalogSymbol::Inductor
            | CatalogSymbol::Diode
    );
    let vertical = matches!(component.orientation, Orientation::Down | Orientation::Up);
    let reference_side = text_horizontal_side(reference, component.bounds);
    let secondary_side = text_horizontal_side(secondary, component.bounds);
    if passive && vertical {
        return if reference_side != 0
            && reference_side == secondary_side
            && (reference_point.y - secondary_point.y).abs() == 1
        {
            0
        } else {
            5_000
        };
    }
    if passive {
        let reference_above = reference.max.y <= component.bounds.min.y;
        let reference_below = reference.min.y >= component.bounds.max.y;
        let secondary_above = secondary.max.y <= component.bounds.min.y;
        let secondary_below = secondary.min.y >= component.bounds.max.y;
        let reference_centered = reference_side == 0;
        let secondary_centered = secondary_side == 0;
        return if reference_centered && secondary_centered && reference_above && secondary_below {
            0
        } else if reference_centered
            && secondary_centered
            && ((reference_above && secondary_above) || (reference_below && secondary_below))
            && (reference_point.y - secondary_point.y).abs() == 1
        {
            100
        } else if reference_side != 0
            && reference_side == secondary_side
            && (1..=2).contains(&(reference_point.y - secondary_point.y).abs())
        {
            250
        } else {
            5_000
        };
    }
    if matches!(
        component.symbol,
        CatalogSymbol::VoltageSource | CatalogSymbol::CurrentSource
    ) {
        let center_y = (component.bounds.min.y + component.bounds.max.y) / 2;
        let secondary_above_or_below =
            secondary.max.y <= component.bounds.min.y || secondary.min.y >= component.bounds.max.y;
        return if reference_side < 0
            && secondary_side > 0
            && reference_point.y == secondary_point.y
            && (component.bounds.min.y..=component.bounds.max.y).contains(&reference_point.y)
        {
            0
        } else if reference_side < 0
            && reference_point.y == center_y
            && secondary_side == 0
            && secondary_above_or_below
        {
            100
        } else {
            2_000
        };
    }
    usize::try_from(
        (reference_point.x - secondary_point.x).abs()
            + (reference_point.y - secondary_point.y).abs(),
    )
    .unwrap_or(usize::MAX / 16)
        * 4
}

fn rect_manhattan_gap(left: Rect, right: Rect) -> usize {
    let dx = if left.max.x < right.min.x {
        right.min.x - left.max.x
    } else if right.max.x < left.min.x {
        left.min.x - right.max.x
    } else {
        0
    };
    let dy = if left.max.y < right.min.y {
        right.min.y - left.max.y
    } else if right.max.y < left.min.y {
        left.min.y - right.max.y
    } else {
        0
    };
    usize::try_from(dx.saturating_add(dy)).unwrap_or(usize::MAX)
}

fn place_component_texts(
    components: &[SchematicComponent],
    labels: &[NetLabel],
    wires: &[SchematicWire],
) -> Vec<SchematicText> {
    let component_obstacles: Vec<_> = components
        .iter()
        .map(|component| component.bounds)
        .collect();
    let label_obstacles: Vec<_> = labels.iter().map(semantic_label_bounds).collect();
    let mut placed = Vec::<SchematicText>::new();
    for component in components {
        let display_model = component
            .model
            .as_deref()
            .filter(|model| !model.starts_with("KESSETSU_"));
        let secondary = component
            .value
            .as_deref()
            .filter(|text| !text.is_empty())
            .map(|text| (TextRole::Value, text))
            .or_else(|| display_model.map(|text| (TextRole::Model, text)));
        let reference_text = component.reference.as_str();
        let placed_obstacles: Vec<_> = placed.iter().map(|text| text.bounds).collect();
        let placement_context = TextPlacementContext {
            components,
            component_obstacles: &component_obstacles,
            label_obstacles: &label_obstacles,
            placed_obstacles: &placed_obstacles,
            wires,
        };
        if let Some((secondary_role, secondary_text)) = secondary {
            let reference_candidates = component_text_candidates(component, TextRole::Reference);
            let secondary_candidates = component_text_candidates(component, secondary_role);
            let mut pairs = Vec::new();
            for (reference_index, (reference_point, reference_anchor)) in
                reference_candidates.into_iter().enumerate()
            {
                let reference_bounds =
                    text_bounds(reference_point, reference_anchor, reference_text);
                let reference_penalty = text_candidate_penalty(
                    reference_bounds,
                    reference_point,
                    component,
                    &placement_context,
                    reference_index,
                );
                for (secondary_index, (secondary_point, secondary_anchor)) in
                    secondary_candidates.iter().copied().enumerate()
                {
                    let secondary_bounds =
                        text_bounds(secondary_point, secondary_anchor, secondary_text);
                    let secondary_penalty = text_candidate_penalty(
                        secondary_bounds,
                        secondary_point,
                        component,
                        &placement_context,
                        secondary_index,
                    );
                    let pair_collision =
                        usize::from(reference_bounds.overlaps_interior(secondary_bounds)) * 20_000;
                    let style = text_pair_style_penalty(
                        component,
                        reference_bounds,
                        reference_point,
                        secondary_bounds,
                        secondary_point,
                    );
                    pairs.push((
                        reference_penalty + secondary_penalty + pair_collision + style,
                        reference_point,
                        reference_anchor,
                        reference_bounds,
                        secondary_point,
                        secondary_anchor,
                        secondary_bounds,
                    ));
                }
            }
            pairs.sort_by_key(|pair| (pair.0, pair.1, pair.2 as u8, pair.4, pair.5 as u8));
            let (
                _,
                reference_point,
                reference_anchor,
                reference_bounds,
                secondary_point,
                secondary_anchor,
                secondary_bounds,
            ) = pairs[0];
            placed.push(SchematicText {
                id: format!("T{:04}", placed.len() + 1),
                component: component.id.clone(),
                role: TextRole::Reference,
                text: reference_text.to_string(),
                point: reference_point,
                offset_eighths: Point::new(0, 0),
                anchor: reference_anchor,
                bounds: reference_bounds,
            });
            placed.push(SchematicText {
                id: format!("T{:04}", placed.len() + 1),
                component: component.id.clone(),
                role: secondary_role,
                text: secondary_text.to_string(),
                point: secondary_point,
                offset_eighths: Point::new(0, 0),
                anchor: secondary_anchor,
                bounds: secondary_bounds,
            });
        } else {
            let mut candidates = component_text_candidates(component, TextRole::Reference)
                .into_iter()
                .enumerate()
                .map(|(index, (point, anchor))| {
                    let bounds = text_bounds(point, anchor, reference_text);
                    let penalty =
                        text_candidate_penalty(bounds, point, component, &placement_context, index);
                    (penalty, point, anchor, bounds)
                })
                .collect::<Vec<_>>();
            candidates.sort_by_key(|candidate| (candidate.0, candidate.1, candidate.2 as u8));
            let (_, point, anchor, bounds) = candidates[0];
            placed.push(SchematicText {
                id: format!("T{:04}", placed.len() + 1),
                component: component.id.clone(),
                role: TextRole::Reference,
                text: reference_text.to_string(),
                point,
                offset_eighths: Point::new(0, 0),
                anchor,
                bounds,
            });
        }
    }
    placed
}

const TEXT_SUBGRID: i32 = 8;
const TEXT_CLEARANCE: i32 = 2;
// Vertical symbols such as resistors extend slightly beyond their logical
// component bounds after rotation. Start-anchored text on the right needs a
// little more room so the first glyph clears that visual overhang.
const RIGHT_TEXT_CLEARANCE: i32 = 4;
const TEXT_LINE_GAP: i32 = 0;

#[derive(Debug, Clone, Copy)]
struct FineTextPlacement {
    point: Point,
    anchor: TextAnchor,
}

fn fine_rect(rect: Rect) -> Rect {
    Rect {
        min: Point::new(rect.min.x * TEXT_SUBGRID, rect.min.y * TEXT_SUBGRID),
        max: Point::new(rect.max.x * TEXT_SUBGRID, rect.max.y * TEXT_SUBGRID),
    }
}

fn component_ink_bounds(component: &SchematicComponent) -> Rect {
    let (x0, y0, x1, y1) = crate::component::symbol_ink_bounds_eighths(component.symbol);
    let width = if matches!(component.symbol, CatalogSymbol::OpAmp) {
        24
    } else {
        16
    };
    let points: Vec<_> = [
        Point::new(x0, y0),
        Point::new(x0, y1),
        Point::new(x1, y0),
        Point::new(x1, y1),
    ]
    .into_iter()
    .map(|point| {
        transform_local_point(point, width, component.orientation, component.mirrored_x)
            .offset(component.origin.x * 8, component.origin.y * 8)
    })
    .collect();
    Rect {
        min: Point::new(
            points.iter().map(|p| p.x).min().unwrap(),
            points.iter().map(|p| p.y).min().unwrap(),
        ),
        max: Point::new(
            points.iter().map(|p| p.x).max().unwrap(),
            points.iter().map(|p| p.y).max().unwrap(),
        ),
    }
}

fn component_text_bounds(component: &SchematicComponent) -> Rect {
    let logical = fine_rect(component.bounds);
    let ink = component_ink_bounds(component);
    Rect {
        min: Point::new(logical.min.x.min(ink.min.x), logical.min.y.min(ink.min.y)),
        max: Point::new(logical.max.x.max(ink.max.x), logical.max.y.max(ink.max.y)),
    }
}

fn text_height_eighths(role: TextRole) -> i32 {
    if role == TextRole::Reference { 4 } else { 3 }
}

fn text_width_eighths(text: &SchematicText) -> i32 {
    let character_width = if text.role == TextRole::Reference {
        3
    } else {
        2
    };
    i32::try_from(text.text.chars().count())
        .unwrap_or(i32::MAX / character_width)
        .saturating_mul(character_width)
        .max(2)
}

fn fine_text_bounds_at(text: &SchematicText, placement: FineTextPlacement) -> Rect {
    let width = text_width_eighths(text);
    let (min_x, max_x) = match placement.anchor {
        TextAnchor::Start => (placement.point.x, placement.point.x.saturating_add(width)),
        TextAnchor::Middle => {
            let left = width / 2;
            (
                placement.point.x.saturating_sub(left),
                placement.point.x.saturating_add(width - left),
            )
        }
        TextAnchor::End => (placement.point.x.saturating_sub(width), placement.point.x),
    };
    Rect {
        min: Point::new(
            min_x,
            placement
                .point
                .y
                .saturating_sub(text_height_eighths(text.role)),
        ),
        max: Point::new(max_x, placement.point.y.saturating_add(1)),
    }
}

fn fine_text_placement(text: &SchematicText) -> FineTextPlacement {
    FineTextPlacement {
        point: Point::new(
            text.point.x * TEXT_SUBGRID + text.offset_eighths.x,
            text.point.y * TEXT_SUBGRID + text.offset_eighths.y,
        ),
        anchor: text.anchor,
    }
}

fn rendered_text_bounds(text: &SchematicText) -> Rect {
    fine_text_bounds_at(text, fine_text_placement(text))
}

fn centered_baseline(center_y: i32, text: &SchematicText) -> i32 {
    center_y + (text_height_eighths(text.role) - 1) / 2
}

fn pair_fine_candidates(
    component: &SchematicComponent,
    reference: &SchematicText,
    secondary: &SchematicText,
) -> Vec<[FineTextPlacement; 2]> {
    let bounds = component_text_bounds(component);
    let center_x = (bounds.min.x + bounds.max.x) / 2;
    let center_y = (bounds.min.y + bounds.max.y) / 2;
    let reference_height = text_height_eighths(reference.role);
    let secondary_height = text_height_eighths(secondary.role);

    let secondary_above = bounds.min.y - TEXT_CLEARANCE - 1;
    let reference_above = secondary_above - secondary_height - TEXT_LINE_GAP - 1;
    let reference_below = bounds.max.y + TEXT_CLEARANCE + reference_height;
    let secondary_below = reference_below + 1 + TEXT_LINE_GAP + secondary_height;
    let reference_side = center_y - (reference_height + TEXT_LINE_GAP) / 2;
    let secondary_side = reference_side + 1 + TEXT_LINE_GAP + secondary_height;

    let above = [
        FineTextPlacement {
            point: Point::new(center_x, reference_above),
            anchor: TextAnchor::Middle,
        },
        FineTextPlacement {
            point: Point::new(center_x, secondary_above),
            anchor: TextAnchor::Middle,
        },
    ];
    let below = [
        FineTextPlacement {
            point: Point::new(center_x, reference_below),
            anchor: TextAnchor::Middle,
        },
        FineTextPlacement {
            point: Point::new(center_x, secondary_below),
            anchor: TextAnchor::Middle,
        },
    ];
    let left = [
        FineTextPlacement {
            point: Point::new(bounds.min.x - TEXT_CLEARANCE, reference_side),
            anchor: TextAnchor::End,
        },
        FineTextPlacement {
            point: Point::new(bounds.min.x - TEXT_CLEARANCE, secondary_side),
            anchor: TextAnchor::End,
        },
    ];
    let right = [
        FineTextPlacement {
            point: Point::new(bounds.max.x + RIGHT_TEXT_CLEARANCE, reference_side),
            anchor: TextAnchor::Start,
        },
        FineTextPlacement {
            point: Point::new(bounds.max.x + RIGHT_TEXT_CLEARANCE, secondary_side),
            anchor: TextAnchor::Start,
        },
    ];
    let split = [
        FineTextPlacement {
            point: Point::new(
                bounds.min.x - TEXT_CLEARANCE,
                centered_baseline(center_y, reference),
            ),
            anchor: TextAnchor::End,
        },
        FineTextPlacement {
            point: Point::new(
                bounds.max.x + RIGHT_TEXT_CLEARANCE,
                centered_baseline(center_y, secondary),
            ),
            anchor: TextAnchor::Start,
        },
    ];

    let vertical = matches!(component.orientation, Orientation::Down | Orientation::Up);
    let passive = matches!(
        component.symbol,
        CatalogSymbol::Resistor
            | CatalogSymbol::Capacitor
            | CatalogSymbol::Inductor
            | CatalogSymbol::Diode
    );
    let mut candidates = if matches!(
        component.symbol,
        CatalogSymbol::VoltageSource | CatalogSymbol::CurrentSource
    ) {
        vec![above, below, left, right, split]
    } else if passive && vertical {
        vec![right, left, above, below]
    } else if passive {
        vec![above, below, left, right]
    } else {
        vec![above, right, left, below, split]
    };
    // A supply caption or a centre-height signal escape can obstruct all four
    // centred blocks even on an otherwise isolated symbol. Moving the symbol
    // cannot resolve collisions with its own pins. Try nearby corner blocks
    // before asking the layout to allocate more space; keep the pair intact.
    for (pair, horizontal) in [(above, true), (below, true), (left, false), (right, false)] {
        for offset in [-TEXT_SUBGRID, TEXT_SUBGRID] {
            candidates.push(pair.map(|mut placement| {
                placement.point = if horizontal {
                    placement.point.offset(offset, 0)
                } else {
                    placement.point.offset(0, offset)
                };
                placement
            }));
        }
    }
    candidates
}

fn single_fine_candidates(
    component: &SchematicComponent,
    text: &SchematicText,
) -> Vec<FineTextPlacement> {
    let bounds = component_text_bounds(component);
    let center_x = (bounds.min.x + bounds.max.x) / 2;
    let center_y = (bounds.min.y + bounds.max.y) / 2;
    let height = text_height_eighths(text.role);
    vec![
        FineTextPlacement {
            point: Point::new(
                bounds.min.x - TEXT_CLEARANCE,
                bounds.min.y - TEXT_CLEARANCE - 1,
            ),
            anchor: TextAnchor::End,
        },
        FineTextPlacement {
            point: Point::new(
                bounds.max.x + RIGHT_TEXT_CLEARANCE,
                bounds.min.y - TEXT_CLEARANCE - 1,
            ),
            anchor: TextAnchor::Start,
        },
        FineTextPlacement {
            point: Point::new(center_x, bounds.min.y - TEXT_CLEARANCE - 1),
            anchor: TextAnchor::Middle,
        },
        FineTextPlacement {
            point: Point::new(
                bounds.max.x + RIGHT_TEXT_CLEARANCE,
                centered_baseline(center_y, text),
            ),
            anchor: TextAnchor::Start,
        },
        FineTextPlacement {
            point: Point::new(
                bounds.min.x - TEXT_CLEARANCE,
                centered_baseline(center_y, text),
            ),
            anchor: TextAnchor::End,
        },
        FineTextPlacement {
            point: Point::new(center_x, bounds.max.y + TEXT_CLEARANCE + height),
            anchor: TextAnchor::Middle,
        },
    ]
}

fn fine_path_crosses_text(bounds: Rect, wire: &SchematicWire) -> bool {
    wire.points.windows(2).any(|pair| {
        let start = Point::new(pair[0].x * TEXT_SUBGRID, pair[0].y * TEXT_SUBGRID);
        let end = Point::new(pair[1].x * TEXT_SUBGRID, pair[1].y * TEXT_SUBGRID);
        if start.y == end.y {
            let min_x = start.x.min(end.x);
            let max_x = start.x.max(end.x);
            start.y > bounds.min.y
                && start.y < bounds.max.y
                && max_x > bounds.min.x
                && min_x < bounds.max.x
        } else if start.x == end.x {
            let min_y = start.y.min(end.y);
            let max_y = start.y.max(end.y);
            start.x > bounds.min.x
                && start.x < bounds.max.x
                && max_y > bounds.min.y
                && min_y < bounds.max.y
        } else {
            false
        }
    })
}

fn fine_text_candidate_is_clear(
    candidates: &[(usize, FineTextPlacement)],
    texts: &[SchematicText],
    components: &[SchematicComponent],
    labels: &[NetLabel],
    wires: &[SchematicWire],
    settled: &[Rect],
) -> bool {
    let bounds: Vec<_> = candidates
        .iter()
        .map(|(index, placement)| fine_text_bounds_at(&texts[*index], *placement))
        .collect();
    if bounds.iter().any(|text_bounds| {
        components
            .iter()
            .any(|component| text_bounds.overlaps_interior(component_text_bounds(component)))
            || labels
                .iter()
                .any(|label| text_bounds.overlaps_interior(fine_rect(semantic_label_bounds(label))))
            || wires
                .iter()
                .any(|wire| fine_path_crosses_text(*text_bounds, wire))
            || settled
                .iter()
                .any(|other| text_bounds.overlaps_interior(*other))
    }) {
        return false;
    }
    for (index, left) in bounds.iter().enumerate() {
        if bounds[index + 1..]
            .iter()
            .any(|right| left.overlaps_interior(*right))
        {
            return false;
        }
    }
    true
}

fn ceil_subgrid(value: i32) -> i32 {
    -((-value).div_euclid(TEXT_SUBGRID))
}

fn apply_fine_text_placement(text: &mut SchematicText, placement: FineTextPlacement) {
    let bounds = fine_text_bounds_at(text, placement);
    let point = Point::new(
        placement.point.x.div_euclid(TEXT_SUBGRID),
        placement.point.y.div_euclid(TEXT_SUBGRID),
    );
    text.point = point;
    text.offset_eighths = Point::new(
        placement.point.x - point.x * TEXT_SUBGRID,
        placement.point.y - point.y * TEXT_SUBGRID,
    );
    text.anchor = placement.anchor;
    text.bounds = Rect {
        min: Point::new(
            bounds.min.x.div_euclid(TEXT_SUBGRID),
            bounds.min.y.div_euclid(TEXT_SUBGRID),
        ),
        max: Point::new(ceil_subgrid(bounds.max.x), ceil_subgrid(bounds.max.y)),
    };
}

fn refine_component_texts(
    texts: &mut [SchematicText],
    components: &[SchematicComponent],
    labels: &[NetLabel],
    wires: &[SchematicWire],
) {
    let mut settled: BTreeMap<String, Rect> = texts
        .iter()
        .map(|text| (text.id.clone(), rendered_text_bounds(text)))
        .collect();
    for component in components {
        let indexes: Vec<_> = texts
            .iter()
            .enumerate()
            .filter_map(|(index, text)| (text.component == component.id).then_some(index))
            .collect();
        for index in &indexes {
            settled.remove(&texts[*index].id);
        }
        let settled_obstacles: Vec<_> = settled.values().copied().collect();
        let selected = if indexes.len() == 2 {
            let reference_index = indexes
                .iter()
                .copied()
                .find(|index| texts[*index].role == TextRole::Reference)
                .unwrap_or(indexes[0]);
            let secondary_index = indexes
                .iter()
                .copied()
                .find(|index| *index != reference_index)
                .unwrap_or(indexes[1]);
            let mut candidates: Vec<_> =
                pair_fine_candidates(component, &texts[reference_index], &texts[secondary_index])
                    .into_iter()
                    .map(|pair| vec![(reference_index, pair[0]), (secondary_index, pair[1])])
                    .collect();
            candidates.push(vec![
                (
                    reference_index,
                    fine_text_placement(&texts[reference_index]),
                ),
                (
                    secondary_index,
                    fine_text_placement(&texts[secondary_index]),
                ),
            ]);
            candidates.into_iter().find(|candidate| {
                fine_text_candidate_is_clear(
                    candidate,
                    texts,
                    components,
                    labels,
                    wires,
                    &settled_obstacles,
                )
            })
        } else if indexes.len() == 1 {
            let index = indexes[0];
            let mut candidates: Vec<_> = single_fine_candidates(component, &texts[index])
                .into_iter()
                .map(|placement| vec![(index, placement)])
                .collect();
            candidates.push(vec![(index, fine_text_placement(&texts[index]))]);
            candidates.into_iter().find(|candidate| {
                fine_text_candidate_is_clear(
                    candidate,
                    texts,
                    components,
                    labels,
                    wires,
                    &settled_obstacles,
                )
            })
        } else {
            None
        };

        if let Some(selected) = selected {
            for (index, placement) in selected {
                apply_fine_text_placement(&mut texts[index], placement);
                settled.insert(texts[index].id.clone(), rendered_text_bounds(&texts[index]));
            }
        } else {
            // A failed refinement still leaves visible text in the drawing.
            settled.extend(indexes.iter().map(|index| {
                (
                    texts[*index].id.clone(),
                    rendered_text_bounds(&texts[*index]),
                )
            }));
        }
    }
}

/// Reserve coherent annotations before rerouting a crowded drawing. This is a
/// fallback for layouts that the ordinary wire-first pass cannot annotate well.
fn plan_annotation_blocks(
    components: &[SchematicComponent],
    labels: &[NetLabel],
) -> Result<Vec<SchematicText>, String> {
    let mut texts = place_component_texts(components, labels, &[]);
    let mut settled = Vec::new();
    for component in components {
        let indexes: Vec<_> = texts
            .iter()
            .enumerate()
            .filter_map(|(index, text)| (text.component == component.id).then_some(index))
            .collect();
        let candidates: Vec<Vec<_>> = if indexes.len() == 2 {
            pair_fine_candidates(component, &texts[indexes[0]], &texts[indexes[1]])
                .into_iter()
                .map(|pair| vec![(indexes[0], pair[0]), (indexes[1], pair[1])])
                .collect()
        } else if indexes.len() == 1 {
            single_fine_candidates(component, &texts[indexes[0]])
                .into_iter()
                .map(|point| vec![(indexes[0], point)])
                .collect()
        } else {
            Vec::new()
        };
        let Some(selected) = candidates.into_iter().find(|candidate| {
            fine_text_candidate_is_clear(candidate, &texts, components, labels, &[], &settled)
                && !components
                    .iter()
                    .flat_map(|component| &component.pins)
                    .filter(|pin| {
                        pin.net.is_some()
                            && !labels
                                .iter()
                                .any(|label| label.point == pin.point && Some(label.net) == pin.net)
                    })
                    .any(|pin| {
                        let bounds: Vec<_> = candidate
                            .iter()
                            .map(|(index, placement)| {
                                fine_text_bounds_at(&texts[*index], *placement)
                            })
                            .collect();
                        path_hits_annotations(&[pin.point, pin.escape], &bounds)
                    })
        }) else {
            return Err(component.id.clone());
        };
        for (index, placement) in selected {
            apply_fine_text_placement(&mut texts[index], placement);
            settled.push(rendered_text_bounds(&texts[index]));
        }
    }
    Ok(texts)
}

fn annotations_need_space(
    texts: &[SchematicText],
    components: &[SchematicComponent],
    labels: &[NetLabel],
    wires: &[SchematicWire],
) -> bool {
    for component in components {
        let owned: Vec<_> = texts
            .iter()
            .filter(|text| text.component == component.id)
            .collect();
        let placements: Vec<_> = owned
            .iter()
            .map(|text| rendered_text_bounds(text))
            .collect();
        if placements.iter().any(|bounds| {
            rect_manhattan_gap(*bounds, fine_rect(component.bounds)) > 12
                || components
                    .iter()
                    .any(|other| bounds.overlaps_interior(component_text_bounds(other)))
                || labels
                    .iter()
                    .any(|label| bounds.overlaps_interior(fine_rect(semantic_label_bounds(label))))
                || wires
                    .iter()
                    .any(|wire| fine_path_crosses_text(*bounds, wire))
                || texts
                    .iter()
                    .filter(|text| text.component != component.id)
                    .any(|text| bounds.overlaps_interior(rendered_text_bounds(text)))
        }) {
            return true;
        }
        if placements.len() == 2 && rect_manhattan_gap(placements[0], placements[1]) > 8 {
            return true;
        }
    }
    false
}

fn oriented_between(
    component: &IRComponent,
    graph: &NetlistGraph,
    first: NetId,
    second: NetId,
    forward: Orientation,
    reverse: Orientation,
) -> Option<Orientation> {
    let p1 = graph.get_net(&component.id, "p1")?;
    let p2 = graph.get_net(&component.id, "p2")?;
    if p1 == first && p2 == second {
        Some(forward)
    } else if p1 == second && p2 == first {
        Some(reverse)
    } else {
        None
    }
}

fn bridge_placement(circuit: &CircuitIR, graph: &NetlistGraph) -> Option<Vec<SchematicComponent>> {
    let sources: Vec<_> = circuit
        .components
        .iter()
        .filter(|component| {
            matches!(
                component.kind,
                ComponentKind::VoltageSource | ComponentKind::CurrentSource
            )
        })
        .collect();
    let passives: Vec<_> = circuit
        .components
        .iter()
        .filter(|component| is_two_pin_passive(&component.kind))
        .collect();
    if sources.len() != 1 || passives.len() != 5 || circuit.components.len() != 6 {
        return None;
    }
    let source = sources[0];
    let top = graph.get_net(&source.id, "plus")?;
    let bottom = graph.get_net(&source.id, "minus")?;
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    for component in &passives {
        let nets = component_nets(component, graph);
        if nets.contains(&top) && !nets.contains(&bottom) {
            let mid = nets.iter().copied().find(|net| *net != top)?;
            upper.push((mid, *component));
        } else if nets.contains(&bottom) && !nets.contains(&top) {
            let mid = nets.iter().copied().find(|net| *net != bottom)?;
            lower.push((mid, *component));
        }
    }
    if upper.len() != 2 || lower.len() != 2 {
        return None;
    }
    upper.sort_by_key(|(mid, component)| (*mid, component.id.as_str()));
    lower.sort_by_key(|(mid, component)| (*mid, component.id.as_str()));
    let mut branches = Vec::new();
    for (mid, upper_component) in upper {
        let lower_component = lower
            .iter()
            .find(|(candidate, _)| *candidate == mid)
            .map(|(_, component)| *component)?;
        branches.push((mid, upper_component, lower_component));
    }
    if branches.len() != 2 || branches[0].0 == branches[1].0 {
        return None;
    }
    let bridge = passives.iter().copied().find(|component| {
        let nets = component_nets(component, graph);
        nets.len() == 2 && nets.contains(&branches[0].0) && nets.contains(&branches[1].0)
    })?;

    let mut placed = Vec::new();
    placed.push(placed_component(
        source,
        graph,
        Orientation::Down,
        Point::new(3, 5),
    ));
    for (index, (mid, upper_component, lower_component)) in branches.iter().enumerate() {
        let x = 9 + i32::try_from(index).ok()? * 8;
        let upper_orientation = oriented_between(
            upper_component,
            graph,
            top,
            *mid,
            Orientation::Down,
            Orientation::Up,
        )?;
        let lower_orientation = oriented_between(
            lower_component,
            graph,
            *mid,
            bottom,
            Orientation::Down,
            Orientation::Up,
        )?;
        placed.push(placed_component(
            upper_component,
            graph,
            upper_orientation,
            Point::new(x, 5),
        ));
        placed.push(placed_component(
            lower_component,
            graph,
            lower_orientation,
            Point::new(x, 12),
        ));
    }
    let bridge_orientation = oriented_between(
        bridge,
        graph,
        branches[0].0,
        branches[1].0,
        Orientation::Right,
        Orientation::Left,
    )?;
    placed.push(placed_component(
        bridge,
        graph,
        bridge_orientation,
        Point::new(12, 9),
    ));
    placed.sort_by(|left, right| left.id.cmp(&right.id));
    Some(placed)
}

fn differential_pair_placement(
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    supplies: &BTreeSet<NetId>,
) -> Option<Vec<SchematicComponent>> {
    let mut transistors: Vec<_> = circuit
        .components
        .iter()
        .filter(|component| matches!(component.kind, ComponentKind::BJT(_)))
        .collect();
    if transistors.len() != 2 {
        return None;
    }
    transistors.sort_by(|left, right| left.id.cmp(&right.id));
    let tail = graph.get_net(&transistors[0].id, "e")?;
    if graph.get_net(&transistors[1].id, "e") != Some(tail) {
        return None;
    }
    let base_nets = [
        graph.get_net(&transistors[0].id, "b")?,
        graph.get_net(&transistors[1].id, "b")?,
    ];
    let collector_nets = [
        graph.get_net(&transistors[0].id, "c")?,
        graph.get_net(&transistors[1].id, "c")?,
    ];
    if base_nets[0] == base_nets[1] || collector_nets[0] == collector_nets[1] {
        return None;
    }
    let collector_loads: Vec<_> = collector_nets
        .iter()
        .map(|collector_net| {
            circuit.components.iter().find(|component| {
                is_two_pin_passive(&component.kind)
                    && component_nets(component, graph).contains(collector_net)
                    && component_nets(component, graph)
                        .iter()
                        .any(|net| supplies.contains(net))
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let input_sources: Vec<_> = base_nets
        .iter()
        .map(|base_net| {
            circuit.components.iter().find(|component| {
                matches!(
                    component.kind,
                    ComponentKind::VoltageSource | ComponentKind::CurrentSource
                ) && graph.get_net(&component.id, "plus") == Some(*base_net)
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let tail_source = circuit.components.iter().find(|component| {
        matches!(component.kind, ComponentKind::CurrentSource)
            && graph.get_net(&component.id, "plus") == Some(tail)
    })?;
    let supply_source = circuit.components.iter().find(|component| {
        matches!(component.kind, ComponentKind::VoltageSource)
            && graph
                .get_net(&component.id, "plus")
                .is_some_and(|net| supplies.contains(&net))
    })?;
    let recognized: BTreeSet<_> = transistors
        .iter()
        .chain(collector_loads.iter())
        .chain(input_sources.iter())
        .chain([&tail_source, &supply_source])
        .map(|component| component.id.as_str())
        .collect();
    if recognized.len() != circuit.components.len() {
        return None;
    }

    let mut placed = vec![
        placed_component(transistors[0], graph, Orientation::Right, Point::new(13, 8)),
        placed_component_mirrored(
            transistors[1],
            graph,
            Orientation::Right,
            true,
            Point::new(24, 8),
        ),
        placed_component(
            collector_loads[0],
            graph,
            orientation_for(collector_loads[0], graph),
            Point::new(14, 3),
        ),
        placed_component(
            collector_loads[1],
            graph,
            orientation_for(collector_loads[1], graph),
            Point::new(23, 3),
        ),
        placed_component(input_sources[0], graph, Orientation::Down, Point::new(5, 9)),
        placed_component(
            input_sources[1],
            graph,
            Orientation::Down,
            Point::new(29, 9),
        ),
        placed_component(tail_source, graph, Orientation::Down, Point::new(18, 15)),
        placed_component(supply_source, graph, Orientation::Down, Point::new(3, 17)),
    ];
    placed.sort_by(|left, right| left.id.cmp(&right.id));
    Some(placed)
}

fn single_transistor_stage_placement(
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    supplies: &BTreeSet<NetId>,
) -> Option<Vec<SchematicComponent>> {
    let transistor = circuit.components.iter().find(|component| {
        matches!(
            component.kind,
            ComponentKind::MOSFET(_) | ComponentKind::BJT(_) | ComponentKind::JFET(_)
        )
    })?;
    if circuit
        .components
        .iter()
        .filter(|component| {
            matches!(
                component.kind,
                ComponentKind::MOSFET(_) | ComponentKind::BJT(_) | ComponentKind::JFET(_)
            )
        })
        .count()
        != 1
    {
        return None;
    }
    let (input_pin, upper_pin, lower_pin) = match transistor.kind {
        ComponentKind::MOSFET(_) | ComponentKind::JFET(_) => ("g", "d", "s"),
        ComponentKind::BJT(_) => ("b", "c", "e"),
        _ => return None,
    };
    let gate = graph.get_net(&transistor.id, input_pin)?;
    let drain = graph.get_net(&transistor.id, upper_pin)?;
    let source = graph.get_net(&transistor.id, lower_pin)?;

    let drain_resistor = circuit.components.iter().find(|component| {
        is_two_pin_passive(&component.kind)
            && component_nets(component, graph).contains(&drain)
            && component_nets(component, graph)
                .iter()
                .any(|net| supplies.contains(net))
    })?;
    let source_resistor = circuit.components.iter().find(|component| {
        is_two_pin_passive(&component.kind)
            && component_nets(component, graph).contains(&source)
            && component_nets(component, graph).contains(&NetId::GROUND)
    })?;
    let load = circuit.components.iter().find(|component| {
        component.id != drain_resistor.id
            && is_two_pin_passive(&component.kind)
            && component_nets(component, graph).contains(&drain)
            && component_nets(component, graph).contains(&NetId::GROUND)
    })?;
    let input_source = circuit.components.iter().find(|component| {
        matches!(
            component.kind,
            ComponentKind::VoltageSource | ComponentKind::CurrentSource
        ) && graph.get_net(&component.id, "plus") == Some(gate)
    })?;
    let supply_source = circuit.components.iter().find(|component| {
        matches!(component.kind, ComponentKind::VoltageSource)
            && graph
                .get_net(&component.id, "plus")
                .is_some_and(|net| supplies.contains(&net))
    })?;
    let recognized: BTreeSet<_> = [
        transistor,
        drain_resistor,
        source_resistor,
        load,
        input_source,
        supply_source,
    ]
    .into_iter()
    .map(|component| component.id.as_str())
    .collect();
    if recognized.len() != circuit.components.len() {
        return None;
    }
    let supply = component_nets(drain_resistor, graph)
        .into_iter()
        .find(|net| supplies.contains(net))?;
    let mut placed = vec![
        placed_component(transistor, graph, Orientation::Right, Point::new(13, 7)),
        placed_component(
            drain_resistor,
            graph,
            oriented_between(
                drain_resistor,
                graph,
                supply,
                drain,
                Orientation::Down,
                Orientation::Up,
            )?,
            Point::new(14, 2),
        ),
        placed_component(
            source_resistor,
            graph,
            oriented_between(
                source_resistor,
                graph,
                source,
                NetId::GROUND,
                Orientation::Down,
                Orientation::Up,
            )?,
            Point::new(14, 12),
        ),
        placed_component(
            load,
            graph,
            oriented_between(
                load,
                graph,
                drain,
                NetId::GROUND,
                Orientation::Down,
                Orientation::Up,
            )?,
            Point::new(21, 7),
        ),
        placed_component(input_source, graph, Orientation::Down, Point::new(4, 8)),
        placed_component(supply_source, graph, Orientation::Down, Point::new(2, 15)),
    ];
    placed.sort_by(|left, right| left.id.cmp(&right.id));
    Some(placed)
}

fn diode_clamp_placement(
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    supplies: &BTreeSet<NetId>,
) -> Option<Vec<SchematicComponent>> {
    let diodes: Vec<_> = circuit
        .components
        .iter()
        .filter(|component| matches!(component.kind, ComponentKind::Diode))
        .collect();
    if diodes.len() != 2 {
        return None;
    }
    let output = graph
        .net_names
        .keys()
        .copied()
        .filter(|net| *net != NetId::GROUND && !supplies.contains(net))
        .find(|net| connected_pin_count(circuit, graph, *net) >= 4)?;
    let upper = diodes.iter().copied().find(|component| {
        let nets = component_nets(component, graph);
        nets.contains(&output) && nets.iter().any(|net| supplies.contains(net))
    })?;
    let lower = diodes.iter().copied().find(|component| {
        let nets = component_nets(component, graph);
        nets.contains(&output) && nets.contains(&NetId::GROUND)
    })?;
    let load = circuit.components.iter().find(|component| {
        is_two_pin_passive(&component.kind)
            && !matches!(component.kind, ComponentKind::Diode)
            && component_nets(component, graph).contains(&output)
            && component_nets(component, graph).contains(&NetId::GROUND)
    })?;
    let input_resistor = circuit.components.iter().find(|component| {
        is_two_pin_passive(&component.kind)
            && !matches!(component.kind, ComponentKind::Diode)
            && component.id != load.id
            && component_nets(component, graph).contains(&output)
    })?;
    let input_net = component_nets(input_resistor, graph)
        .into_iter()
        .find(|net| *net != output)?;
    let input_source = circuit.components.iter().find(|component| {
        matches!(
            component.kind,
            ComponentKind::VoltageSource | ComponentKind::CurrentSource
        ) && graph.get_net(&component.id, "plus") == Some(input_net)
    })?;
    let supply_source = circuit.components.iter().find(|component| {
        matches!(component.kind, ComponentKind::VoltageSource)
            && graph
                .get_net(&component.id, "plus")
                .is_some_and(|net| supplies.contains(&net))
    })?;
    let supply = component_nets(upper, graph)
        .into_iter()
        .find(|net| supplies.contains(net))?;
    let recognized: BTreeSet<_> = [
        upper,
        lower,
        load,
        input_resistor,
        input_source,
        supply_source,
    ]
    .into_iter()
    .map(|component| component.id.as_str())
    .collect();
    if recognized.len() != circuit.components.len() {
        return None;
    }
    let mut placed = vec![
        placed_component(input_source, graph, Orientation::Down, Point::new(3, 8)),
        placed_component(
            input_resistor,
            graph,
            oriented_between(
                input_resistor,
                graph,
                input_net,
                output,
                Orientation::Right,
                Orientation::Left,
            )?,
            Point::new(9, 8),
        ),
        placed_component(
            upper,
            graph,
            oriented_between(
                upper,
                graph,
                supply,
                output,
                Orientation::Down,
                Orientation::Up,
            )?,
            Point::new(14, 3),
        ),
        placed_component(
            lower,
            graph,
            oriented_between(
                lower,
                graph,
                output,
                NetId::GROUND,
                Orientation::Down,
                Orientation::Up,
            )?,
            Point::new(14, 11),
        ),
        placed_component(
            load,
            graph,
            oriented_between(
                load,
                graph,
                output,
                NetId::GROUND,
                Orientation::Down,
                Orientation::Up,
            )?,
            Point::new(20, 8),
        ),
        placed_component(supply_source, graph, Orientation::Down, Point::new(2, 15)),
    ];
    placed.sort_by(|left, right| left.id.cmp(&right.id));
    Some(placed)
}

fn small_parallel_network_placement(
    circuit: &CircuitIR,
    graph: &NetlistGraph,
) -> Option<Vec<SchematicComponent>> {
    if !(3..=4).contains(&circuit.components.len())
        || circuit
            .components
            .iter()
            .any(|component| component_definition(&component.kind).pins.len() != 2)
    {
        return None;
    }
    let mut network_nets = BTreeSet::new();
    for component in &circuit.components {
        let nets = component_nets(component, graph);
        if nets.len() != 2 {
            return None;
        }
        network_nets.extend(nets);
    }
    if network_nets.len() != 2
        || circuit
            .components
            .iter()
            .any(|component| component_nets(component, graph) != network_nets)
    {
        return None;
    }

    let top_net = circuit
        .components
        .iter()
        .filter(|component| {
            matches!(
                component.kind,
                ComponentKind::VoltageSource | ComponentKind::CurrentSource
            )
        })
        .find_map(|component| graph.get_net(&component.id, "plus"))
        .or_else(|| {
            network_nets
                .iter()
                .copied()
                .find(|net| *net != NetId::GROUND)
        })
        .or_else(|| network_nets.iter().copied().next())?;
    let mut ordered: Vec<_> = circuit.components.iter().collect();
    ordered.sort_by_key(|component| {
        let class = match component.kind {
            ComponentKind::VoltageSource => 0,
            ComponentKind::CurrentSource => 1,
            _ => 2,
        };
        (class, component.id.as_str())
    });
    let mut placed = Vec::new();
    for (index, component) in ordered.into_iter().enumerate() {
        let first_pin = component_definition(&component.kind).pins.first()?;
        let first_net = graph.get_net(&component.id, first_pin.name)?;
        let orientation = if first_net == top_net {
            Orientation::Down
        } else {
            Orientation::Up
        };
        let index = i32::try_from(index).ok()?;
        placed.push(placed_component(
            component,
            graph,
            orientation,
            Point::new(4 + index * 6, 8),
        ));
    }
    placed.sort_by(|left, right| left.id.cmp(&right.id));
    Some(placed)
}

// Keep complementary branches in their electrical order, independently of
// reference spelling. Apply the same ordering to the passives attached to each
// branch so ballast/bias wiring does not cross simply because ids sort backwards.
fn complementary_branch_order(
    component: &IRComponent,
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    supplies: &BTreeSet<NetId>,
) -> i8 {
    let rail_order = |active: &IRComponent| {
        if !matches!(active.kind, ComponentKind::BJT(_)) {
            return None;
        }
        let rail = graph.get_net(&active.id, "c")?;
        supplies.contains(&rail).then(|| {
            if supply_points_down(&graph.get_net_name(rail)) {
                1
            } else {
                -1
            }
        })
    };
    if let Some(order) = rail_order(component) {
        return order;
    }
    if !is_two_pin_passive(&component.kind) {
        return 0;
    }
    let nets = component_nets(component, graph);
    let orders: BTreeSet<_> = circuit
        .components
        .iter()
        .filter(|active| {
            ["b", "e"].into_iter().any(|pin| {
                graph
                    .get_net(&active.id, pin)
                    .is_some_and(|net| nets.contains(&net))
            })
        })
        .filter_map(rail_order)
        .collect();
    if orders.len() == 1 {
        *orders.first().unwrap()
    } else {
        0
    }
}

fn place_components(
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    supplies: &BTreeSet<NetId>,
) -> Vec<SchematicComponent> {
    if let Some(parallel) = small_parallel_network_placement(circuit, graph) {
        return parallel;
    }
    if let Some(bridge) = bridge_placement(circuit, graph) {
        return bridge;
    }
    if let Some(pair) = differential_pair_placement(circuit, graph, supplies) {
        return pair;
    }
    if let Some(stage) = single_transistor_stage_placement(circuit, graph, supplies) {
        return stage;
    }
    if let Some(clamp) = diode_clamp_placement(circuit, graph, supplies) {
        return clamp;
    }
    let analysis = flow_analysis(circuit, graph, supplies);
    let mut layers: BTreeMap<(usize, PlacementLane), Vec<&IRComponent>> = BTreeMap::new();
    for component in &circuit.components {
        layers
            .entry((
                effective_placement_rank(component, circuit, graph, &analysis.component_ranks),
                placement_lane(component, circuit, graph, supplies),
            ))
            .or_default()
            .push(component);
    }
    for components in layers.values_mut() {
        components.sort_by_key(|component| {
            (
                feedback_group_order(component, circuit, graph),
                complementary_branch_order(component, circuit, graph, supplies),
                component.id.as_str(),
            )
        });
    }

    const MAIN_Y: i32 = 10;
    let compact_passive_chain = circuit.components.iter().all(|component| {
        is_two_pin_passive(&component.kind)
            || matches!(
                component.kind,
                ComponentKind::VoltageSource | ComponentKind::CurrentSource
            )
    });
    let rank_spacing = if circuit.components.len() <= 4 || compact_passive_chain {
        6
    } else {
        8
    };
    let main_counts: BTreeMap<_, _> = layers
        .iter()
        .filter_map(|((rank, lane), components)| {
            (*lane == PlacementLane::Main).then_some((*rank, components.len()))
        })
        .collect();
    let max_main_count = main_counts.values().copied().max().unwrap_or(1);
    let power_y =
        MAIN_Y + 7 + i32::try_from(max_main_count.saturating_sub(1)).unwrap_or(i32::MAX / 7) * 7;
    let mut result = Vec::new();
    let mut power_index = 0_i32;
    let source_columns: Vec<Vec<String>> = layers
        .iter()
        .filter(|((_, lane), components)| {
            *lane == PlacementLane::Main
                && components.len() > 1
                && components.iter().all(|component| {
                    matches!(
                        component.kind,
                        ComponentKind::VoltageSource | ComponentKind::CurrentSource
                    )
                })
        })
        .map(|(_, components)| {
            components
                .iter()
                .map(|component| component.id.clone())
                .collect()
        })
        .collect();
    for ((rank, lane), components) in layers {
        for (index, component) in components.iter().enumerate() {
            let orientation = feedback_orientation(component, circuit, graph)
                .or_else(|| wired_rail_orientation(component, graph, supplies))
                .unwrap_or_else(|| orientation_for(component, graph));
            let rank_x = 4 + i32::try_from(rank).unwrap_or(i32::MAX / rank_spacing) * rank_spacing;
            let index = i32::try_from(index).unwrap_or(i32::MAX / 6);
            let desired = match lane {
                PlacementLane::Upper => Point::new(rank_x, 3 + index * 4),
                PlacementLane::Main => {
                    let count = i32::try_from(components.len()).unwrap_or(i32::MAX / 7);
                    let row_offset = if count == 1 {
                        0
                    } else {
                        index * 7 - (count - 1) * 3
                    };
                    let y = match component.kind {
                        ComponentKind::OpAmp => MAIN_Y - 2 + row_offset,
                        ComponentKind::BJT(_)
                        | ComponentKind::MOSFET(_)
                        | ComponentKind::JFET(_) => MAIN_Y - 1 + row_offset,
                        _ => MAIN_Y + row_offset,
                    };
                    Point::new(rank_x, y)
                }
                PlacementLane::Lower => {
                    let main_count = i32::try_from(main_counts.get(&rank).copied().unwrap_or(0))
                        .unwrap_or(i32::MAX / 7);
                    let contains_feedback = components
                        .iter()
                        .any(|candidate| is_feedback_passive(candidate, circuit, graph));
                    let (column, row) = if contains_feedback {
                        (0, index)
                    } else if components.len() > 4 {
                        (index / 4, index % 4)
                    } else {
                        (index, 0)
                    };
                    if compact_passive_chain
                        && components.len() <= 2
                        && is_two_pin_passive(&component.kind)
                        && component_nets(component, graph).contains(&NetId::GROUND)
                    {
                        Point::new(rank_x - i32::from(main_count > 0) * 2 + index * 5, MAIN_Y)
                    } else {
                        Point::new(
                            rank_x + column * 5,
                            MAIN_Y + 5 + (main_count - 1).max(0) * 7 + row * 4,
                        )
                    }
                }
                PlacementLane::PowerBlock => {
                    // A rail drawn as wires (no supply-name marker) starts at
                    // the top left so it runs along the top of the drawing.
                    let y = if powers_wired_rail(component, graph, supplies) {
                        MAIN_Y - 4
                    } else {
                        power_y
                    };
                    let point = Point::new(1 + power_index * 5, y);
                    power_index += 1;
                    point
                }
            };
            result.push(placed_component(component, graph, orientation, desired));
        }
    }
    for column in &source_columns {
        order_sources_by_targets(column, &mut result);
    }
    align_grounded_output_loads(circuit, graph, &mut result);
    result.sort_by(|left, right| left.id.cmp(&right.id));
    result
}

/// Reorder a column of stacked sources so each one sits level with the pins it
/// drives (barycenter of the target pins). Without this, identifier order can
/// put a control source above the signal source and cross their wires.
fn order_sources_by_targets(column: &[String], placed: &mut [SchematicComponent]) {
    let target_y = |id: &str, placed: &[SchematicComponent]| -> Option<i32> {
        let source = placed.iter().find(|component| component.id == id)?;
        let nets: BTreeSet<_> = source
            .pins
            .iter()
            .filter_map(|pin| pin.net)
            .filter(|net| *net != NetId::GROUND)
            .collect();
        let targets: Vec<i32> = placed
            .iter()
            .filter(|component| !column.contains(&component.id))
            .flat_map(|component| component.pins.iter())
            .filter(|pin| pin.net.is_some_and(|net| nets.contains(&net)))
            .map(|pin| pin.point.y)
            .collect();
        let count = i32::try_from(targets.len()).ok()?;
        (count > 0).then(|| targets.iter().sum::<i32>() * 10 / count)
    };
    let mut slots: Vec<(String, i32)> = column
        .iter()
        .filter_map(|id| {
            placed
                .iter()
                .find(|component| &component.id == id)
                .map(|component| (id.clone(), component.origin.y))
        })
        .collect();
    if slots.len() != column.len() {
        return;
    }
    let mut keyed: Vec<(i32, usize, String)> = Vec::new();
    for (index, (id, _)) in slots.iter().enumerate() {
        let Some(y) = target_y(id, placed) else {
            return;
        };
        keyed.push((y, index, id.clone()));
    }
    keyed.sort();
    slots.sort_by_key(|(_, y)| *y);
    for ((_, _, id), (_, slot_y)) in keyed.iter().zip(&slots) {
        if let Some(component) = placed.iter_mut().find(|component| &component.id == id) {
            let dy = *slot_y - component.origin.y;
            translate_component(component, 0, dy);
        }
    }
}

fn build_nets(
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    _supplies: &BTreeSet<NetId>,
) -> Vec<SchematicNet> {
    let mut pins: BTreeMap<NetId, Vec<PinRef>> = BTreeMap::new();
    for component in &circuit.components {
        for pin in component_definition(&component.kind).pins {
            if let Some(net) = graph.get_net(&component.id, pin.name) {
                pins.entry(net)
                    .or_default()
                    .push(PinRef::new(&component.id, pin.name));
            }
        }
    }
    pins.into_iter()
        .map(|(id, mut pins)| {
            pins.sort();
            let name = graph.get_net_name(id);
            let named_supply = matches!(
                name.to_ascii_uppercase().as_str(),
                "VCC" | "VDD" | "VEE" | "VSS" | "+V" | "-V"
            );
            let kind = if id == NetId::GROUND {
                NetKind::Ground
            } else if named_supply {
                NetKind::Supply
            } else {
                NetKind::Signal
            };
            SchematicNet {
                id,
                name,
                kind,
                pins,
            }
        })
        .collect()
}

fn placement_envelope(component: &SchematicComponent, labels: &[NetLabel]) -> Rect {
    let mut bounds = component.bounds;
    if bounds.min.x == bounds.max.x {
        bounds.min.x -= 1;
        bounds.max.x += 1;
    }
    if bounds.min.y == bounds.max.y {
        bounds.min.y -= 1;
        bounds.max.y += 1;
    }
    for pin in &component.pins {
        bounds.min.x = bounds.min.x.min(pin.escape.x);
        bounds.min.y = bounds.min.y.min(pin.escape.y);
        bounds.max.x = bounds.max.x.max(pin.escape.x);
        bounds.max.y = bounds.max.y.max(pin.escape.y);
    }
    for label in labels
        .iter()
        .filter(|label| label.attached_to.component == component.id)
    {
        let envelope = semantic_label_bounds(label);
        bounds.min.x = bounds.min.x.min(envelope.min.x);
        bounds.min.y = bounds.min.y.min(envelope.min.y);
        bounds.max.x = bounds.max.x.max(envelope.max.x);
        bounds.max.y = bounds.max.y.max(envelope.max.y);
    }
    bounds
}

/// Legalization settles components one at a time and moves later ones out of
/// the way, so anchors go first: active devices, then their feedback network,
/// then everything else (identifier order inside each group).
fn legalization_priority(circuit: &CircuitIR, graph: &NetlistGraph) -> BTreeMap<String, u8> {
    circuit
        .components
        .iter()
        .map(|component| {
            let priority = match component.kind {
                ComponentKind::OpAmp
                | ComponentKind::BJT(_)
                | ComponentKind::MOSFET(_)
                | ComponentKind::JFET(_)
                | ComponentKind::ExternalDevice(crate::ir::ExternalDeviceFamily::Comparator) => 0,
                _ => 1 + feedback_group_order(component, circuit, graph),
            };
            (component.id.clone(), priority)
        })
        .collect()
}

fn legalize_placement(
    circuit: &CircuitIR,
    nets: &[SchematicNet],
    components: &mut [SchematicComponent],
    priority: &BTreeMap<String, u8>,
) -> Result<(), SchematicError> {
    let labels = build_semantic_labels(circuit, components, nets)?;
    let mut settled: Vec<(Rect, bool)> = Vec::new();
    let mut order: Vec<usize> = (0..components.len()).collect();
    order.sort_by_key(|index| {
        let component = &components[*index];
        (
            priority.get(&component.id).copied().unwrap_or(u8::MAX),
            component.id.clone(),
        )
    });
    for index in order {
        let component = &mut components[index];
        let bounds = placement_envelope(component, &labels);
        let label_only = component.pins.iter().all(|pin| {
            pin.net.is_none()
                || labels.iter().any(|label| {
                    label.attached_to.component == component.id && label.attached_to.pin == pin.name
                })
        });
        let clear = |candidate: Rect| {
            !settled.iter().any(|(other, other_label_only)| {
                if label_only && *other_label_only {
                    candidate.overlaps_interior(*other)
                } else {
                    candidate.overlaps(*other)
                }
            })
        };
        let mut selected = None;
        if clear(bounds) {
            selected = Some((0, 0));
        }
        for radius in 1..=128 {
            if selected.is_some() {
                break;
            }
            for dy in [-radius, radius] {
                let candidate = Rect {
                    min: bounds.min.offset(0, dy),
                    max: bounds.max.offset(0, dy),
                };
                if clear(candidate) {
                    selected = Some((0, dy));
                    break;
                }
            }
        }
        let Some((dx, dy)) = selected else {
            return Err(SchematicError {
                message: format!(
                    "cannot allocate clear symbol/rail space for {}",
                    component.id
                ),
            });
        };
        translate_component(component, dx, dy);
        settled.push((
            Rect {
                min: bounds.min.offset(dx, dy),
                max: bounds.max.offset(dx, dy),
            },
            label_only,
        ));
    }
    Ok(())
}

fn is_explicit_name(circuit: &CircuitIR, name: &str) -> bool {
    circuit.nets.iter().any(|candidate| candidate == name)
}

fn label_net(circuit: &CircuitIR, net: &SchematicNet) -> bool {
    net.kind != NetKind::Signal || (is_explicit_name(circuit, &net.name) && net.pins.len() >= 8)
}

fn route_bounds(components: &[SchematicComponent], labels: &[NetLabel], net_count: usize) -> Rect {
    let mut min_x = components
        .iter()
        .map(|component| component.bounds.min.x)
        .min()
        .unwrap_or(0);
    let mut min_y = components
        .iter()
        .map(|component| component.bounds.min.y)
        .min()
        .unwrap_or(0);
    let mut max_x = components
        .iter()
        .map(|component| component.bounds.max.x)
        .max()
        .unwrap_or(0);
    let mut max_y = components
        .iter()
        .map(|component| component.bounds.max.y)
        .max()
        .unwrap_or(0);
    for bounds in labels.iter().map(semantic_label_bounds) {
        min_x = min_x.min(bounds.min.x);
        min_y = min_y.min(bounds.min.y);
        max_x = max_x.max(bounds.max.x);
        max_y = max_y.max(bounds.max.y);
    }
    let margin = 8 + net_count as i32 * 2;
    Rect {
        min: Point::new(min_x - margin, min_y - margin),
        max: Point::new(max_x + margin, max_y + margin),
    }
}

fn blocked_points(components: &[SchematicComponent], labels: &[NetLabel]) -> BTreeSet<Point> {
    let mut blocked = BTreeSet::new();
    for component in components {
        for x in component.bounds.min.x..=component.bounds.max.x {
            for y in component.bounds.min.y..=component.bounds.max.y {
                blocked.insert(Point::new(x, y));
            }
        }
    }
    for bounds in labels.iter().map(semantic_label_bounds) {
        for x in bounds.min.x..=bounds.max.x {
            for y in bounds.min.y..=bounds.max.y {
                blocked.insert(Point::new(x, y));
            }
        }
    }
    blocked
}

fn compress_path(points: Vec<Point>) -> Vec<Point> {
    let mut result: Vec<Point> = Vec::new();
    for point in points {
        if result.len() >= 2 {
            let a = result[result.len() - 2];
            let b = result[result.len() - 1];
            if ((a.x == b.x && b.x == point.x) || (a.y == b.y && b.y == point.y))
                && b.x >= a.x.min(point.x)
                && b.x <= a.x.max(point.x)
                && b.y >= a.y.min(point.y)
                && b.y <= a.y.max(point.y)
            {
                result.pop();
            }
        }
        if result.last() != Some(&point) {
            result.push(point);
        }
    }
    result
}

#[derive(Clone, Copy)]
struct RoutingContext<'a> {
    blocked: &'a BTreeSet<Point>,
    occupied: &'a BTreeMap<Point, NetId>,
    net: NetId,
    annotations: &'a [Rect],
}

/// Grid cost of crossing a foreign wire. A clear hop reads better than a long
/// loop around the drawing, so a crossing costs about one short detour.
const CROSSING_COST: u32 = 24;

fn route_grid(
    start: Point,
    goal: Point,
    bounds: Rect,
    context: RoutingContext<'_>,
) -> Option<Vec<Point>> {
    let RoutingContext {
        blocked,
        occupied,
        net,
        annotations,
    } = context;
    if [start, goal]
        .iter()
        .any(|point| occupied.get(point).is_some_and(|other| *other != net))
    {
        return None;
    }
    if start == goal {
        return Some(vec![start]);
    }
    const DIRECTIONS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let start_state = (start, 4_u8);
    let mut frontier = BinaryHeap::new();
    let heuristic = |point: Point| point.x.abs_diff(goal.x) + point.y.abs_diff(goal.y);
    frontier.push(Reverse((heuristic(start), 0_u32, start.x, start.y, 4_u8)));
    let mut costs = BTreeMap::new();
    costs.insert(start_state, 0_u32);
    let mut previous: BTreeMap<(Point, u8), (Point, u8)> = BTreeMap::new();
    let mut found = None;

    while let Some(Reverse((_, cost, x, y, direction))) = frontier.pop() {
        let point = Point::new(x, y);
        if point == goal {
            found = Some((point, direction));
            break;
        }
        if costs.get(&(point, direction)).copied() != Some(cost) {
            continue;
        }
        for (next_direction, (dx, dy)) in DIRECTIONS.iter().copied().enumerate() {
            let next = point.offset(dx, dy);
            if !bounds.contains(next) || (blocked.contains(&next) && next != goal) {
                continue;
            }
            if path_hits_annotations(&[point, next], annotations) {
                continue;
            }
            // At a foreign wire, continue straight across its interior. A bend,
            // endpoint or parallel run would be a conductive/ambiguous contact.
            if occupied.get(&point).is_some_and(|other| *other != net)
                && direction != next_direction as u8
            {
                continue;
            }
            if occupied.get(&next).is_some_and(|other| *other != net)
                && !legal_transverse_crossing(next, dx == 0, occupied)
            {
                continue;
            }
            let bend_cost = u32::from(direction != 4 && direction != next_direction as u8) * 4;
            let crossing_cost = occupied
                .get(&next)
                .filter(|occupied_net| **occupied_net != net)
                .map_or(0, |_| CROSSING_COST);
            let next_cost = cost + 1 + bend_cost + crossing_cost;
            let next_state = (next, next_direction as u8);
            if costs
                .get(&next_state)
                .is_none_or(|existing| next_cost < *existing)
            {
                costs.insert(next_state, next_cost);
                previous.insert(next_state, (point, direction));
                frontier.push(Reverse((
                    next_cost + heuristic(next),
                    next_cost,
                    next.x,
                    next.y,
                    next_direction as u8,
                )));
            }
        }
    }

    let mut state = found?;
    let mut path = vec![state.0];
    while state != start_state {
        state = previous[&state];
        path.push(state.0);
    }
    path.reverse();
    Some(compress_path(path))
}

fn point_touches_annotations(point: Point, annotations: &[Rect]) -> bool {
    let px = point.x * TEXT_SUBGRID;
    let py = point.y * TEXT_SUBGRID;
    annotations.iter().any(|bounds| {
        px >= bounds.min.x && px <= bounds.max.x && py >= bounds.min.y && py <= bounds.max.y
    })
}

fn hub_is_available(
    point: Point,
    bounds: Rect,
    blocked: &BTreeSet<Point>,
    occupied: &BTreeMap<Point, NetId>,
    net: NetId,
    annotations: &[Rect],
) -> bool {
    if !bounds.contains(point)
        || blocked.contains(&point)
        || occupied.get(&point).is_some_and(|other| *other != net)
        || point_touches_annotations(point, annotations)
    {
        return false;
    }
    if annotations.is_empty() {
        return true;
    }
    // When annotation boxes are active, ensure the hub has at least two open
    // orthogonal exits so it is not trapped in a narrow text pocket.
    const DIRECTIONS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let open_exits = DIRECTIONS
        .into_iter()
        .filter(|&(dx, dy)| {
            let next = point.offset(dx, dy);
            bounds.contains(next)
                && !blocked.contains(&next)
                && !path_hits_annotations(&[point, next], annotations)
                && occupied.get(&next).is_none_or(|other| {
                    *other == net || legal_transverse_crossing(next, dx == 0, occupied)
                })
        })
        .count();
    open_exits >= 2
}

fn nearest_open_hubs(
    candidate: Point,
    bounds: Rect,
    blocked: &BTreeSet<Point>,
    occupied: &BTreeMap<Point, NetId>,
    net: NetId,
    annotations: &[Rect],
    limit: usize,
) -> Vec<Point> {
    let mut hubs = Vec::new();
    let mut seen = BTreeSet::new();
    if seen.insert(candidate)
        && hub_is_available(candidate, bounds, blocked, occupied, net, annotations)
    {
        hubs.push(candidate);
    }
    for radius in 1_i32..=12 {
        if hubs.len() >= limit {
            break;
        }
        for dx in -radius..=radius {
            let dy = radius - dx.abs();
            for signed_dy in [dy, -dy] {
                if hubs.len() >= limit {
                    break;
                }
                let point = candidate.offset(dx, signed_dy);
                if seen.insert(point)
                    && hub_is_available(point, bounds, blocked, occupied, net, annotations)
                {
                    hubs.push(point);
                }
            }
        }
    }
    hubs
}

fn orthogonal_route(start: Point, goal: Point, context: RoutingContext<'_>) -> Option<Vec<Point>> {
    let RoutingContext {
        blocked,
        occupied,
        net,
        annotations,
    } = context;
    let candidates = [
        vec![start, Point::new(goal.x, start.y), goal],
        vec![start, Point::new(start.x, goal.y), goal],
    ];
    candidates
        .into_iter()
        .map(compress_path)
        .filter_map(|path| {
            if path_hits_annotations(&path, annotations) {
                return None;
            }
            let points = points_on_path(&path);
            if points
                .iter()
                .any(|point| *point != start && *point != goal && blocked.contains(point))
            {
                return None;
            }
            if !path_contacts_are_legal(&path, occupied, net) {
                return None;
            }
            let crossing_cost = points
                .iter()
                .filter(|point| occupied.get(point).is_some_and(|other| *other != net))
                .count()
                * 1_000;
            let length = points.len();
            Some((crossing_cost + length, path))
        })
        .min_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)))
        .map(|(_, path)| path)
}

fn legal_transverse_crossing(
    point: Point,
    vertical: bool,
    occupied: &BTreeMap<Point, NetId>,
) -> bool {
    let Some(net) = occupied.get(&point) else {
        return true;
    };
    let same = |dx, dy| occupied.get(&point.offset(dx, dy)) == Some(net);
    if vertical {
        same(-1, 0) && same(1, 0) && !same(0, -1) && !same(0, 1)
    } else {
        same(0, -1) && same(0, 1) && !same(-1, 0) && !same(1, 0)
    }
}

fn path_contacts_are_legal(path: &[Point], occupied: &BTreeMap<Point, NetId>, net: NetId) -> bool {
    let points = points_on_path(path);
    for (index, point) in points.iter().enumerate() {
        if occupied.get(point).is_some_and(|other| *other != net) {
            if index == 0 || index + 1 == points.len() {
                return false;
            }
            let before = points[index - 1];
            let after = points[index + 1];
            let vertical = before.x == point.x && after.x == point.x;
            let horizontal = before.y == point.y && after.y == point.y;
            if !(vertical || horizontal) || !legal_transverse_crossing(*point, vertical, occupied) {
                return false;
            }
        }
    }
    true
}

fn direct_pin_route(
    start: Point,
    goal: Point,
    start_ref: &PinRef,
    goal_ref: &PinRef,
    components: &[SchematicComponent],
    occupied: &BTreeMap<Point, NetId>,
    net: NetId,
) -> Option<Vec<Point>> {
    if start.x != goal.x && start.y != goal.y {
        return None;
    }
    let pin_side = |reference: &PinRef| {
        components
            .iter()
            .find(|component| component.id == reference.component)?
            .pins
            .iter()
            .find(|pin| pin.name == reference.pin)
            .map(|pin| pin.side)
    };
    let direction = ((goal.x - start.x).signum(), (goal.y - start.y).signum());
    let start_outward = side_vector(pin_side(start_ref)?);
    let goal_outward = side_vector(pin_side(goal_ref)?);
    if direction.0 * start_outward.0 + direction.1 * start_outward.1 < 0
        || -direction.0 * goal_outward.0 + -direction.1 * goal_outward.1 < 0
    {
        return None;
    }
    let path = vec![start, goal];
    if !path_contacts_are_legal(&path, occupied, net) {
        return None;
    }
    let interior = points_on_path(&path)
        .into_iter()
        .filter(|point| *point != start && *point != goal);
    for point in interior {
        if components.iter().any(|component| {
            component.id != start_ref.component
                && component.id != goal_ref.component
                && component.bounds.contains(point)
        }) || occupied.get(&point).is_some_and(|other| *other != net)
        {
            return None;
        }
    }
    Some(path)
}

fn points_on_path(points: &[Point]) -> Vec<Point> {
    let mut result = Vec::new();
    for pair in points.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let dx = (end.x - start.x).signum();
        let dy = (end.y - start.y).signum();
        let mut current = start;
        if result.last() != Some(&current) {
            result.push(current);
        }
        while current != end {
            current = current.offset(dx, dy);
            result.push(current);
        }
    }
    if points.len() == 1 {
        result.push(points[0]);
    }
    result
}

fn path_hits_annotations(points: &[Point], annotations: &[Rect]) -> bool {
    points.windows(2).any(|pair| {
        let a = Point::new(pair[0].x * TEXT_SUBGRID, pair[0].y * TEXT_SUBGRID);
        let b = Point::new(pair[1].x * TEXT_SUBGRID, pair[1].y * TEXT_SUBGRID);
        annotations.iter().any(|bounds| {
            if a.y == b.y {
                a.y > bounds.min.y
                    && a.y < bounds.max.y
                    && a.x.max(b.x) > bounds.min.x
                    && a.x.min(b.x) < bounds.max.x
            } else {
                a.x > bounds.min.x
                    && a.x < bounds.max.x
                    && a.y.max(b.y) > bounds.min.y
                    && a.y.min(b.y) < bounds.max.y
            }
        })
    })
}

fn pin_maps(
    components: &[SchematicComponent],
) -> (BTreeMap<PinRef, (Point, Point)>, BTreeMap<Point, PinRef>) {
    let mut anchors = BTreeMap::new();
    let mut by_point = BTreeMap::new();
    for component in components {
        for pin in &component.pins {
            let reference = PinRef::new(&component.id, &pin.name);
            anchors.insert(reference.clone(), (pin.point, pin.escape));
            by_point.insert(pin.point, reference);
        }
    }
    (anchors, by_point)
}

fn pin_flow(circuit: &CircuitIR, reference: &PinRef) -> Option<PinFlow> {
    let component = circuit
        .components
        .iter()
        .find(|component| component.id == reference.component)?;
    component_definition(&component.kind)
        .pins
        .iter()
        .find(|pin| pin.name == reference.pin)
        .map(|pin| pin.flow)
}

type RoutedElements = (
    Vec<SchematicWire>,
    Vec<Junction>,
    Vec<Crossing>,
    Vec<NetLabel>,
);

fn build_semantic_labels(
    circuit: &CircuitIR,
    components: &[SchematicComponent],
    nets: &[SchematicNet],
) -> Result<Vec<NetLabel>, SchematicError> {
    let (anchors, _) = pin_maps(components);
    let mut labels = Vec::new();
    for net in nets.iter().filter(|net| label_net(circuit, net)) {
        for pin in &net.pins {
            let (point, _) = anchors.get(pin).ok_or_else(|| SchematicError {
                message: format!("missing anchor for {}", pin.id()),
            })?;
            let side = components
                .iter()
                .find(|component| component.id == pin.component)
                .and_then(|component| component.pins.iter().find(|anchor| anchor.name == pin.pin))
                .map(|anchor| anchor.side)
                .unwrap_or(PinSide::Right);
            labels.push(NetLabel {
                id: format!("L{:04}", labels.len() + 1),
                net: net.id,
                text: net.name.clone(),
                kind: net.kind,
                point: *point,
                side,
                attached_to: pin.clone(),
            });
        }
    }
    Ok(labels)
}

pub(crate) fn route_schematic(
    circuit: &CircuitIR,
    components: &[SchematicComponent],
    nets: &[SchematicNet],
    labels: Vec<NetLabel>,
    annotation_obstacles: &[Rect],
) -> Result<RoutedElements, SchematicError> {
    let (anchors, pin_points) = pin_maps(components);
    let bounds = route_bounds(components, &labels, nets.len());
    let mut base_blocked = blocked_points(components, &labels);
    for bounds in annotation_obstacles {
        for x in ceil_subgrid(bounds.min.x + 1)..=(bounds.max.x - 1).div_euclid(TEXT_SUBGRID) {
            for y in ceil_subgrid(bounds.min.y + 1)..=(bounds.max.y - 1).div_euclid(TEXT_SUBGRID) {
                base_blocked.insert(Point::new(x, y));
            }
        }
    }
    let mut occupied: BTreeMap<Point, NetId> = BTreeMap::new();
    let mut wires = Vec::new();
    let mut junctions: Vec<Junction> = Vec::new();
    let mut labels = labels;
    let mut wire_counter = 1;
    let mut junction_counter = 1;

    for net in nets {
        if net.pins.len() < 2 {
            continue;
        }
        if label_net(circuit, net) {
            continue;
        }
        // Pins, their escape points and existing junctions cannot be crossed by
        // another net, even when the route's goal bypasses body obstacles.
        let mut blocked = base_blocked.clone();
        let mut reserved = BTreeSet::new();
        for component in components {
            for pin in &component.pins {
                if pin.net != Some(net.id) {
                    blocked.insert(pin.point);
                    blocked.insert(pin.escape);
                    reserved.insert(pin.point);
                    reserved.insert(pin.escape);
                }
            }
        }
        for junction in &junctions {
            if junction.net != net.id {
                blocked.insert(junction.point);
                reserved.insert(junction.point);
            }
        }

        if net.pins.len() == 2 {
            let start_ref = &net.pins[0];
            let end_ref = &net.pins[1];
            let (start_point, start_escape) = anchors[start_ref];
            let (end_point, end_escape) = anchors[end_ref];
            if let Some(points) = direct_pin_route(
                start_point,
                end_point,
                start_ref,
                end_ref,
                components,
                &occupied,
                net.id,
            ) {
                if points_on_path(&points)
                    .iter()
                    .any(|point| reserved.contains(point))
                    || path_hits_annotations(&points, annotation_obstacles)
                {
                    // Fall through to the obstacle-aware router below.
                } else {
                    for point in points_on_path(&points) {
                        occupied.entry(point).or_insert(net.id);
                    }
                    wires.push(SchematicWire {
                        id: format!("W{wire_counter:04}"),
                        net: net.id,
                        start: WireEndpoint::pin(start_ref),
                        end: WireEndpoint::pin(end_ref),
                        points,
                    });
                    wire_counter += 1;
                    continue;
                }
            }
            let context = RoutingContext {
                blocked: &blocked,
                occupied: &occupied,
                net: net.id,
                annotations: annotation_obstacles,
            };
            let middle = orthogonal_route(start_escape, end_escape, context)
                .or_else(|| route_grid(start_escape, end_escape, bounds, context))
                .ok_or_else(|| SchematicError {
                    message: format!("could not route net '{}'", net.name),
                })?;
            let mut points = vec![start_point];
            points.extend(middle);
            points.push(end_point);
            let points = compress_path(points);
            for point in points_on_path(&points) {
                occupied.entry(point).or_insert(net.id);
            }
            wires.push(SchematicWire {
                id: format!("W{wire_counter:04}"),
                net: net.id,
                start: WireEndpoint::pin(start_ref),
                end: WireEndpoint::pin(end_ref),
                points,
            });
            wire_counter += 1;
            continue;
        }

        let mut xs: Vec<_> = net.pins.iter().map(|pin| anchors[pin].1.x).collect();
        xs.sort();
        let mut ys: Vec<_> = net.pins.iter().map(|pin| anchors[pin].1.y).collect();
        ys.sort();
        let driver_escapes: Vec<_> = net
            .pins
            .iter()
            .filter(|pin| pin_flow(circuit, pin) == Some(PinFlow::Output))
            .map(|pin| anchors[pin].1)
            .collect();
        let mut pin_points: Vec<_> = net.pins.iter().map(|pin| anchors[pin].0).collect();
        let aligned_pin_hub = if pin_points.iter().all(|point| point.x == pin_points[0].x) {
            pin_points.sort_by_key(|point| point.y);
            Some(pin_points[pin_points.len() / 2])
        } else if pin_points.iter().all(|point| point.y == pin_points[0].y) {
            pin_points.sort_by_key(|point| point.x);
            Some(pin_points[pin_points.len() / 2])
        } else {
            None
        };
        let aligned_hub_is_obstructed = aligned_pin_hub.is_some_and(|aligned| {
            net.pins.iter().any(|pin| {
                let pin_point = anchors[pin].0;
                pin_point != aligned
                    && points_on_path(&[pin_point, aligned]).iter().any(|point| {
                        *point != pin_point && *point != aligned && blocked.contains(point)
                    })
            })
        });
        let candidate = if driver_escapes.len() == 1 {
            driver_escapes[0]
        } else if let Some(aligned) = aligned_pin_hub {
            if aligned_hub_is_obstructed {
                net.pins
                    .iter()
                    .find(|pin| anchors[*pin].0 == aligned)
                    .map(|pin| anchors[pin].1)
                    .unwrap_or(aligned)
            } else {
                aligned
            }
        } else {
            Point::new(xs[xs.len() / 2], ys[ys.len() / 2])
        };
        let mut candidate_hubs = Vec::new();
        if aligned_pin_hub == Some(candidate) {
            candidate_hubs.push(candidate);
        }
        for point in nearest_open_hubs(
            candidate,
            bounds,
            &blocked,
            &occupied,
            net.id,
            annotation_obstacles,
            16,
        ) {
            if !candidate_hubs.contains(&point) {
                candidate_hubs.push(point);
            }
        }
        for pin in &net.pins {
            let escape = anchors[pin].1;
            if !candidate_hubs.contains(&escape)
                && hub_is_available(
                    escape,
                    bounds,
                    &blocked,
                    &occupied,
                    net.id,
                    annotation_obstacles,
                )
            {
                candidate_hubs.push(escape);
            }
        }
        if candidate_hubs.is_empty() {
            return Err(SchematicError {
                message: format!("could not place junction for net '{}'", net.name),
            });
        }
        let junction_id = format!("J{junction_counter:04}");
        let mut last_error = None;
        let mut chosen = None;
        for hub in candidate_hubs {
            let mut trial_occupied = occupied.clone();
            let mut trial_wires = Vec::new();
            let mut trial_wire_counter = wire_counter;
            let mut routed_pins = net.pins.clone();
            routed_pins.sort_by_key(|pin| {
                let escape = anchors[pin].1;
                (
                    (escape.x - hub.x).abs() + (escape.y - hub.y).abs(),
                    pin.clone(),
                )
            });
            let mut failed = None;
            for pin in &routed_pins {
                let (pin_point, escape) = anchors[pin];
                if aligned_pin_hub == Some(hub) && (pin_point.x == hub.x || pin_point.y == hub.y) {
                    let points = compress_path(vec![pin_point, hub]);
                    if path_contacts_are_legal(&points, &trial_occupied, net.id)
                        && !path_hits_annotations(&points, annotation_obstacles)
                        && !points_on_path(&points).iter().any(|point| {
                            *point != pin_point && *point != hub && blocked.contains(point)
                        })
                    {
                        for point in points_on_path(&points) {
                            trial_occupied.entry(point).or_insert(net.id);
                        }
                        trial_wires.push(SchematicWire {
                            id: format!("W{trial_wire_counter:04}"),
                            net: net.id,
                            start: WireEndpoint::pin(pin),
                            end: WireEndpoint::Junction {
                                id: junction_id.clone(),
                            },
                            points,
                        });
                        trial_wire_counter += 1;
                        continue;
                    }
                }
                if pin_point == hub {
                    trial_wires.push(SchematicWire {
                        id: format!("W{trial_wire_counter:04}"),
                        net: net.id,
                        start: WireEndpoint::pin(pin),
                        end: WireEndpoint::Junction {
                            id: junction_id.clone(),
                        },
                        points: vec![pin_point],
                    });
                    trial_occupied.entry(pin_point).or_insert(net.id);
                    trial_wire_counter += 1;
                    continue;
                }
                let context = RoutingContext {
                    blocked: &blocked,
                    occupied: &trial_occupied,
                    net: net.id,
                    annotations: annotation_obstacles,
                };
                let Some(middle) = orthogonal_route(escape, hub, context)
                    .or_else(|| route_grid(escape, hub, bounds, context))
                else {
                    failed = Some(SchematicError {
                        message: format!(
                            "could not route branch of net '{}' from {} at ({}, {}) to junction ({}, {})",
                            net.name,
                            pin.id(),
                            escape.x,
                            escape.y,
                            hub.x,
                            hub.y
                        ),
                    });
                    break;
                };
                let mut points = vec![pin_point];
                points.extend(middle);
                let points = compress_path(points);
                for point in points_on_path(&points) {
                    trial_occupied.entry(point).or_insert(net.id);
                }
                trial_wires.push(SchematicWire {
                    id: format!("W{trial_wire_counter:04}"),
                    net: net.id,
                    start: WireEndpoint::pin(pin),
                    end: WireEndpoint::Junction {
                        id: junction_id.clone(),
                    },
                    points,
                });
                trial_wire_counter += 1;
            }
            if let Some(error) = failed {
                last_error = Some(error);
            } else {
                chosen = Some((hub, trial_occupied, trial_wires, trial_wire_counter));
                break;
            }
        }
        let (hub, next_occupied, next_wires, next_wire_counter) = chosen.ok_or_else(|| {
            last_error.unwrap_or_else(|| SchematicError {
                message: format!("could not place junction for net '{}'", net.name),
            })
        })?;
        junction_counter += 1;
        junctions.push(Junction {
            id: junction_id,
            net: net.id,
            point: hub,
        });
        occupied = next_occupied;
        wires.extend(next_wires);
        wire_counter = next_wire_counter;
    }

    let mut point_wires: BTreeMap<Point, Vec<(&str, NetId)>> = BTreeMap::new();
    let mut net_neighbors: BTreeMap<(Point, NetId), BTreeSet<Point>> = BTreeMap::new();
    for wire in &wires {
        let path = points_on_path(&wire.points);
        for pair in path.windows(2) {
            net_neighbors
                .entry((pair[0], wire.net))
                .or_default()
                .insert(pair[1]);
            net_neighbors
                .entry((pair[1], wire.net))
                .or_default()
                .insert(pair[0]);
        }
        for point in path {
            point_wires
                .entry(point)
                .or_default()
                .push((&wire.id, wire.net));
        }
    }
    // Shared routes must draw every conductive T/four-way join explicitly.
    // Otherwise an EDA reader may interpret a same-net transverse crossing as
    // two disconnected islands even though wire tags describe one net.
    for ((point, net), neighbors) in net_neighbors {
        if neighbors.len() >= 3
            && !pin_points.contains_key(&point)
            && !junctions
                .iter()
                .any(|junction| junction.point == point && junction.net == net)
        {
            junctions.push(Junction {
                id: format!("J{junction_counter:04}"),
                net,
                point,
            });
            junction_counter += 1;
        }
    }
    let mut crossings = Vec::new();
    for (point, entries) in point_wires {
        let nets_here: BTreeSet<_> = entries.iter().map(|(_, net)| *net).collect();
        if nets_here.len() > 1 && !pin_points.contains_key(&point) {
            let nets: Vec<_> = nets_here.into_iter().collect();
            for pair in nets.windows(2) {
                crossings.push(Crossing {
                    id: format!("X{:04}", crossings.len() + 1),
                    point,
                    nets: [pair[0], pair[1]],
                });
            }
        }
    }
    junctions.sort_by(|left, right| left.id.cmp(&right.id));
    crossings.sort_by_key(|crossing| (crossing.point, crossing.nets));
    for (index, crossing) in crossings.iter_mut().enumerate() {
        crossing.id = format!("X{:04}", index + 1);
    }
    labels.sort_by(|left, right| left.id.cmp(&right.id));
    Ok((wires, junctions, crossings, labels))
}

fn endpoint_pin(endpoint: &WireEndpoint) -> Option<PinRef> {
    match endpoint {
        WireEndpoint::Pin { component, pin } => Some(PinRef::new(component, pin)),
        WireEndpoint::Junction { .. } => None,
    }
}

fn connectivity_report(
    circuit: &CircuitIR,
    graph: &NetlistGraph,
    components: &[SchematicComponent],
    wires: &[SchematicWire],
    junctions: &[Junction],
    labels: &[NetLabel],
    crossings: &[Crossing],
) -> ConnectivityReport {
    let mut expected: BTreeMap<NetId, BTreeSet<PinRef>> = BTreeMap::new();
    // Module ports are graph aliases joining expanded physical pins, not
    // drawable symbol pins. Filter only IR-declared virtual components, never
    // infer the expected pin set from what the renderer happened to include.
    let virtual_components: BTreeSet<_> = circuit
        .components
        .iter()
        .filter(|component| component.kind == ComponentKind::ModulePort)
        .map(|component| component.id.as_str())
        .collect();
    for (pin_id, net) in &graph.pin_to_net {
        if let Some((component, pin)) = pin_id.split_once('.') {
            if virtual_components.contains(component) {
                continue;
            }
            expected
                .entry(*net)
                .or_default()
                .insert(PinRef::new(component, pin));
        }
    }
    let mut represented: BTreeMap<NetId, BTreeSet<PinRef>> = BTreeMap::new();
    for wire in wires {
        for endpoint in [&wire.start, &wire.end] {
            if let Some(pin) = endpoint_pin(endpoint) {
                represented.entry(wire.net).or_default().insert(pin);
            }
        }
    }
    for label in labels {
        represented
            .entry(label.net)
            .or_default()
            .insert(label.attached_to.clone());
    }
    let mut errors = Vec::new();
    for (net, expected_pins) in &expected {
        let represented_pins = represented.get(net).cloned().unwrap_or_default();
        if &represented_pins != expected_pins {
            let missing: Vec<_> = expected_pins
                .difference(&represented_pins)
                .map(PinRef::id)
                .collect();
            let extra: Vec<_> = represented_pins
                .difference(expected_pins)
                .map(PinRef::id)
                .collect();
            errors.push(format!(
                "net {net} connectivity mismatch; missing=[{}], extra=[{}]",
                missing.join(","),
                extra.join(",")
            ));
        }
    }
    for net in represented.keys() {
        if !expected.contains_key(net) {
            errors.push(format!("schematic invented net {net}"));
        }
    }
    errors.extend(crate::schematic_geometry::geometry_errors(
        components, wires, junctions, labels, crossings,
    ));
    ConnectivityReport {
        verified: errors.is_empty(),
        expected_connected_pins: expected.values().map(BTreeSet::len).sum(),
        represented_connected_pins: represented.values().map(BTreeSet::len).sum(),
        errors,
    }
}

struct QualityInput<'a> {
    circuit: &'a CircuitIR,
    graph: &'a NetlistGraph,
    supplies: &'a BTreeSet<NetId>,
    components: &'a [SchematicComponent],
    texts: &'a [SchematicText],
    nets: &'a [SchematicNet],
    wires: &'a [SchematicWire],
    labels: &'a [NetLabel],
    crossings: &'a [Crossing],
    bounds: Rect,
}

fn quality_report(input: QualityInput<'_>) -> QualityReport {
    let QualityInput {
        circuit,
        graph,
        supplies,
        components,
        texts,
        nets,
        wires,
        labels,
        crossings,
        bounds,
    } = input;
    let mut symbol_collisions = 0;
    for (index, left) in components.iter().enumerate() {
        for right in &components[index + 1..] {
            if left.bounds.overlaps(right.bounds) {
                symbol_collisions += 1;
            }
        }
    }

    let mut wire_symbol_hits = BTreeSet::new();
    for wire in wires {
        let endpoint_components: BTreeSet<_> = [&wire.start, &wire.end]
            .into_iter()
            .filter_map(endpoint_pin)
            .map(|pin| pin.component)
            .collect();
        for point in points_on_path(&wire.points) {
            for component in components {
                let lands_on_same_net_pin = component
                    .pins
                    .iter()
                    .any(|pin| pin.point == point && pin.net == Some(wire.net));
                let follows_same_net_component_edge =
                    component.pins.iter().any(|pin| pin.net == Some(wire.net))
                        && component.bounds.contains(point)
                        && !(point.x > component.bounds.min.x
                            && point.x < component.bounds.max.x
                            && point.y > component.bounds.min.y
                            && point.y < component.bounds.max.y);
                if !endpoint_components.contains(&component.id)
                    && !lands_on_same_net_pin
                    && !follows_same_net_component_edge
                    && component.bounds.contains(point)
                {
                    wire_symbol_hits.insert((wire.id.clone(), component.id.clone()));
                }
            }
        }
    }

    let mut label_symbol_hits = BTreeSet::new();
    for label in labels {
        let label_bounds = semantic_label_bounds(label);
        for component in components {
            if (component.id != label.attached_to.component || label.kind == NetKind::Supply)
                && fine_rect(label_bounds).overlaps_interior(component_ink_bounds(component))
            {
                label_symbol_hits.insert((label.id.clone(), component.id.clone()));
            }
        }
    }

    let component_by_id: BTreeMap<_, _> = components
        .iter()
        .map(|component| (component.id.as_str(), component))
        .collect();
    let detached_semantic_labels = labels
        .iter()
        .filter(|label| {
            component_by_id
                .get(label.attached_to.component.as_str())
                .and_then(|component| {
                    component
                        .pins
                        .iter()
                        .find(|pin| pin.name == label.attached_to.pin)
                })
                .is_none_or(|pin| pin.point != label.point || pin.side != label.side)
        })
        .count();

    let mut text_symbol_hits = BTreeSet::new();
    for text in texts {
        let text_bounds = rendered_text_bounds(text);
        for component in components {
            if text_bounds.overlaps_interior(component_text_bounds(component)) {
                text_symbol_hits.insert((text.id.clone(), component.id.clone()));
            }
        }
    }
    let mut text_wire_hits = BTreeSet::new();
    for text in texts {
        for wire in wires {
            if fine_path_crosses_text(rendered_text_bounds(text), wire) {
                text_wire_hits.insert((text.id.clone(), wire.id.clone()));
            }
        }
    }
    let mut text_text_hits = BTreeSet::new();
    for (index, left) in texts.iter().enumerate() {
        for right in &texts[index + 1..] {
            if rendered_text_bounds(left).overlaps_interior(rendered_text_bounds(right)) {
                text_text_hits.insert((left.id.clone(), right.id.clone()));
            }
        }
    }
    let mut text_label_hits = BTreeSet::new();
    for text in texts {
        for label in labels {
            if rendered_text_bounds(text).overlaps_interior(fine_rect(semantic_label_bounds(label)))
            {
                text_label_hits.insert((text.id.clone(), label.id.clone()));
            }
        }
    }
    let detached_component_texts = texts
        .iter()
        .filter(|text| {
            component_by_id
                .get(text.component.as_str())
                .is_none_or(|component| {
                    let text_bounds = rendered_text_bounds(text);
                    rect_manhattan_gap(text_bounds, component_text_bounds(component)) > 12
                        && !texts.iter().any(|sibling| {
                            sibling.id != text.id
                                && sibling.component == text.component
                                && rect_manhattan_gap(text_bounds, rendered_text_bounds(sibling))
                                    <= TEXT_LINE_GAP as usize
                                && rect_manhattan_gap(
                                    rendered_text_bounds(sibling),
                                    component_text_bounds(component),
                                ) <= 12
                        })
                })
        })
        .count();
    let component_text_pair_violations = components
        .iter()
        .filter(|component| {
            let reference = texts
                .iter()
                .find(|text| text.component == component.id && text.role == TextRole::Reference);
            let secondary = texts.iter().find(|text| {
                text.component == component.id
                    && matches!(text.role, TextRole::Value | TextRole::Model)
            });
            reference
                .zip(secondary)
                .is_some_and(|(reference, secondary)| {
                    let reference_bounds = rendered_text_bounds(reference);
                    let secondary_bounds = rendered_text_bounds(secondary);
                    rect_manhattan_gap(reference_bounds, secondary_bounds) > 8
                })
        })
        .count();

    let bends = wires
        .iter()
        .map(|wire| wire.points.len().saturating_sub(2))
        .sum();
    let wire_length: usize = wires
        .iter()
        .flat_map(|wire| wire.points.windows(2))
        .map(|pair| {
            usize::try_from((pair[1].x - pair[0].x).abs() + (pair[1].y - pair[0].y).abs())
                .unwrap_or(usize::MAX)
        })
        .sum();
    let direct_wire_length: usize = wires
        .iter()
        .filter_map(|wire| wire.points.first().zip(wire.points.last()))
        .map(|(start, end)| {
            usize::try_from((end.x - start.x).abs() + (end.y - start.y).abs()).unwrap_or(usize::MAX)
        })
        .sum();
    let avoidable_wire_detour = wire_length.saturating_sub(direct_wire_length);
    let wire_detour_per_mille = avoidable_wire_detour
        .saturating_mul(1_000)
        .checked_div(direct_wire_length)
        .unwrap_or(0);
    let aligned_endpoint_wires = wires
        .iter()
        .filter(|wire| {
            wire.points
                .first()
                .zip(wire.points.last())
                .is_some_and(|(start, end)| start.x == end.x || start.y == end.y)
        })
        .count();
    let direct_aligned_wires = wires
        .iter()
        .filter(|wire| {
            wire.points
                .first()
                .zip(wire.points.last())
                .is_some_and(|(start, end)| start.x == end.x || start.y == end.y)
                && wire.points.len() <= 2
        })
        .count();
    let aligned_wire_coverage_per_mille = direct_aligned_wires
        .saturating_mul(1_000)
        .checked_div(aligned_endpoint_wires)
        .unwrap_or(1_000);
    let wire_pin_refs: BTreeSet<_> = wires
        .iter()
        .flat_map(|wire| [&wire.start, &wire.end])
        .filter_map(endpoint_pin)
        .collect();
    let label_pin_refs: BTreeSet<_> = labels
        .iter()
        .map(|label| label.attached_to.clone())
        .collect();
    let local_signal_nets: Vec<_> = nets
        .iter()
        .filter(|net| net.kind == NetKind::Signal && net.pins.len() < 8)
        .collect();
    let global_signal_nets: Vec<_> = nets
        .iter()
        .filter(|net| net.kind == NetKind::Signal && net.pins.len() >= 8)
        .collect();
    let local_signal_pins = local_signal_nets.iter().map(|net| net.pins.len()).sum();
    let wired_local_signal_pins = local_signal_nets
        .iter()
        .flat_map(|net| &net.pins)
        .filter(|pin| wire_pin_refs.contains(*pin))
        .count();
    let local_signal_label_pins = local_signal_nets
        .iter()
        .flat_map(|net| &net.pins)
        .filter(|pin| label_pin_refs.contains(*pin))
        .count();
    let global_signal_label_pins = global_signal_nets
        .iter()
        .flat_map(|net| &net.pins)
        .filter(|pin| label_pin_refs.contains(*pin))
        .count();
    let explicit_wire_coverage_per_mille = wired_local_signal_pins
        .saturating_mul(1_000)
        .checked_div(local_signal_pins)
        .unwrap_or(1_000);

    let analysis = flow_analysis(circuit, graph, supplies);
    let positions: BTreeMap<_, _> = components
        .iter()
        .map(|component| {
            (
                component.id.as_str(),
                (component.bounds.min.x + component.bounds.max.x) / 2,
            )
        })
        .collect();
    let main_components: Vec<_> = circuit
        .components
        .iter()
        .filter(|component| {
            placement_lane(component, circuit, graph, supplies) == PlacementLane::Main
        })
        .collect();
    let mut flow_inversions = 0;
    if bridge_placement(circuit, graph).is_none()
        && differential_pair_placement(circuit, graph, supplies).is_none()
    {
        for (index, left) in main_components.iter().enumerate() {
            for right in &main_components[index + 1..] {
                let left_rank = analysis.component_ranks[&left.id];
                let right_rank = analysis.component_ranks[&right.id];
                let left_x = positions[left.id.as_str()];
                let right_x = positions[right.id.as_str()];
                if (left_rank < right_rank && left_x >= right_x)
                    || (right_rank < left_rank && right_x >= left_x)
                {
                    flow_inversions += 1;
                }
            }
        }
    }

    let content_width = usize::try_from((bounds.max.x - bounds.min.x).max(0)).unwrap_or(usize::MAX);
    let content_height =
        usize::try_from((bounds.max.y - bounds.min.y).max(0)).unwrap_or(usize::MAX);
    let aspect_ratio_milli = content_width
        .saturating_mul(1_000)
        .checked_div(content_height)
        .unwrap_or(0);
    let occupied_area: usize = components
        .iter()
        .map(|component| {
            usize::try_from((component.bounds.max.x - component.bounds.min.x + 1).max(1))
                .unwrap_or(usize::MAX)
                .saturating_mul(
                    usize::try_from((component.bounds.max.y - component.bounds.min.y + 1).max(1))
                        .unwrap_or(usize::MAX),
                )
        })
        .sum();
    let bounds_area = content_width.max(1).saturating_mul(content_height.max(1));
    let occupied_area_per_mille = occupied_area.saturating_mul(1_000) / bounds_area;
    let mut issues = Vec::new();
    if symbol_collisions > 0 {
        issues.push(format!("{symbol_collisions} symbol collision(s)"));
    }
    if !wire_symbol_hits.is_empty() {
        issues.push(format!(
            "{} wire-symbol collision(s)",
            wire_symbol_hits.len()
        ));
    }
    if !label_symbol_hits.is_empty() {
        let examples = label_symbol_hits
            .iter()
            .take(4)
            .map(|(label, component)| format!("{label}->{component}"))
            .collect::<Vec<_>>()
            .join(", ");
        issues.push(format!(
            "{} label-symbol collision(s): {examples}",
            label_symbol_hits.len(),
        ));
    }
    if detached_semantic_labels > 0 {
        issues.push(format!(
            "{detached_semantic_labels} semantic label(s) detached from their pin anchor"
        ));
    }
    if !text_symbol_hits.is_empty() {
        issues.push(format!(
            "{} component-text to symbol collision(s)",
            text_symbol_hits.len()
        ));
    }
    if !text_wire_hits.is_empty() {
        issues.push(format!(
            "{} component-text to wire collision(s)",
            text_wire_hits.len()
        ));
    }
    if !text_text_hits.is_empty() {
        issues.push(format!(
            "{} component-text collision(s)",
            text_text_hits.len()
        ));
    }
    if !text_label_hits.is_empty() {
        issues.push(format!(
            "{} component-text to net-label collision(s)",
            text_label_hits.len()
        ));
    }
    if detached_component_texts > 0 {
        issues.push(format!(
            "{detached_component_texts} component text field(s) detached from their symbol"
        ));
    }
    if component_text_pair_violations > 0 {
        issues.push(format!(
            "{component_text_pair_violations} component reference/value pair style violation(s)"
        ));
    }
    let crossing_limit = if components.len() >= 20 {
        components.len()
    } else {
        (components.len() / 3).min(2)
    };
    if crossings.len() > crossing_limit {
        issues.push(format!(
            "{} geometry crossing(s), limit is {crossing_limit}",
            crossings.len()
        ));
    }
    if local_signal_label_pins > 0 {
        issues.push(format!(
            "{local_signal_label_pins} local signal pin(s) hidden behind labels"
        ));
    }
    if explicit_wire_coverage_per_mille < 1_000 {
        issues.push(format!(
            "local signal explicit-wire coverage is {explicit_wire_coverage_per_mille}/1000"
        ));
    }
    if flow_inversions > 0 {
        issues.push(format!("{flow_inversions} primary-flow inversion(s)"));
    }
    QualityReport {
        passed: symbol_collisions == 0
            && wire_symbol_hits.is_empty()
            && label_symbol_hits.is_empty()
            && detached_semantic_labels == 0
            && text_symbol_hits.is_empty()
            && text_wire_hits.is_empty()
            && text_text_hits.is_empty()
            && text_label_hits.is_empty()
            && detached_component_texts == 0
            && component_text_pair_violations == 0
            && crossings.len() <= crossing_limit
            && local_signal_label_pins == 0
            && explicit_wire_coverage_per_mille == 1_000
            && flow_inversions == 0,
        symbol_collisions,
        wire_symbol_collisions: wire_symbol_hits.len(),
        label_symbol_collisions: label_symbol_hits.len(),
        detached_semantic_labels,
        text_symbol_collisions: text_symbol_hits.len(),
        text_wire_collisions: text_wire_hits.len(),
        text_text_collisions: text_text_hits.len(),
        text_label_collisions: text_label_hits.len(),
        detached_component_texts,
        component_text_pair_violations,
        crossings: crossings.len(),
        crossing_limit,
        bends,
        wire_length,
        avoidable_wire_detour,
        wire_detour_per_mille,
        aligned_endpoint_wires,
        direct_aligned_wires,
        aligned_wire_coverage_per_mille,
        local_signal_pins,
        wired_local_signal_pins,
        explicit_wire_coverage_per_mille,
        global_signal_label_pins,
        local_signal_label_pins,
        flow_inversions,
        content_width,
        content_height,
        aspect_ratio_milli,
        occupied_area_per_mille,
        issues,
    }
}

fn semantic_label_bounds(label: &NetLabel) -> Rect {
    let text_half_width = i32::try_from(label.text.chars().count())
        .unwrap_or(i32::MAX / 2)
        .saturating_add(5)
        / 6;
    match (label.kind, label.side) {
        (NetKind::Ground, PinSide::Left) => Rect {
            min: label.point.offset(-3, 0),
            max: label.point.offset(0, 2),
        },
        (NetKind::Ground, PinSide::Right) => Rect {
            min: label.point.offset(0, 0),
            max: label.point.offset(3, 2),
        },
        (NetKind::Ground, PinSide::Top) => Rect {
            min: label.point.offset(-1, -2),
            max: label.point.offset(1, 0),
        },
        (NetKind::Ground, PinSide::Bottom) => Rect {
            min: label.point.offset(-1, 0),
            max: label.point.offset(1, 2),
        },
        (NetKind::Supply, _) => {
            let anchor = supply_marker_anchor(label);
            let (low, high) = match (label.side, supply_points_down(&label.text)) {
                (PinSide::Top, _) => (-2, 0),
                (PinSide::Bottom, _) => (0, 2),
                (_, true) => (0, 2),
                (_, false) => (-2, 0),
            };
            Rect {
                min: Point::new(
                    (anchor.x - text_half_width).min(label.point.x),
                    (anchor.y + low).min(label.point.y),
                ),
                max: Point::new(
                    (anchor.x + text_half_width).max(label.point.x),
                    (anchor.y + high).max(label.point.y),
                ),
            }
        }
        (NetKind::Signal, PinSide::Top) => Rect {
            min: label.point.offset(0, -2),
            max: label.point.offset(text_half_width * 2 + 2, 0),
        },
        (NetKind::Signal, PinSide::Bottom) => Rect {
            min: label.point.offset(0, 0),
            max: label.point.offset(text_half_width * 2 + 2, 2),
        },
        (NetKind::Signal, PinSide::Left) => Rect {
            min: label.point.offset(-text_half_width * 2 - 2, -1),
            max: label.point.offset(0, 1),
        },
        (NetKind::Signal, PinSide::Right) => Rect {
            min: label.point.offset(0, -1),
            max: label.point.offset(text_half_width * 2 + 2, 1),
        },
    }
}

fn schematic_bounds(
    components: &[SchematicComponent],
    texts: &[SchematicText],
    wires: &[SchematicWire],
    labels: &[NetLabel],
) -> Rect {
    let mut points = Vec::new();
    for component in components {
        points.push(component.bounds.min);
        points.push(component.bounds.max);
    }
    for text in texts {
        points.push(text.bounds.min);
        points.push(text.bounds.max);
    }
    for wire in wires {
        points.extend(wire.points.iter().copied());
    }
    for label in labels {
        let bounds = semantic_label_bounds(label);
        points.push(bounds.min);
        points.push(bounds.max);
    }
    Rect {
        min: Point::new(
            points.iter().map(|point| point.x).min().unwrap_or(0) - 2,
            points.iter().map(|point| point.y).min().unwrap_or(0) - 2,
        ),
        max: Point::new(
            points.iter().map(|point| point.x).max().unwrap_or(0) + 4,
            points.iter().map(|point| point.y).max().unwrap_or(0) + 2,
        ),
    }
}

pub fn generate_schematic(circuit: &CircuitIR) -> Result<Schematic, SchematicError> {
    let graph = NetlistGraph::build(circuit);
    // Expansion interfaces join physical pins in the canonical graph, but are
    // not symbols. Preserve the original graph/node identities while presenting
    // only the physical IR components to drawing and placement heuristics.
    let physical_circuit = circuit
        .components
        .iter()
        .any(|component| component.kind == ComponentKind::ModulePort)
        .then(|| {
            let mut physical = circuit.clone();
            physical
                .components
                .retain(|component| component.kind != ComponentKind::ModulePort);
            physical
        });
    let source_circuit = circuit;
    let circuit = physical_circuit.as_ref().unwrap_or(source_circuit);
    let supplies = supply_nets(circuit, &graph);
    let mut components = place_components(circuit, &graph, &supplies);
    let nets = build_nets(circuit, &graph, &supplies);
    let priority = legalization_priority(circuit, &graph);
    legalize_placement(circuit, &nets, &mut components, &priority)?;
    let mut labels = build_semantic_labels(circuit, &components, &nets)?;
    let (mut wires, mut junctions, mut crossings, routed_labels) =
        route_schematic(circuit, &components, &nets, labels, &[])?;
    labels = routed_labels;
    let mut texts = place_component_texts(&components, &labels, &wires);
    refine_component_texts(&mut texts, &components, &labels, &wires);
    if annotations_need_space(&texts, &components, &labels, &wires) {
        let mut planned = None;
        for _ in 0..64 {
            match plan_annotation_blocks(&components, &labels) {
                Ok(blocks) => {
                    planned = Some(blocks);
                    break;
                }
                Err(id) => {
                    let index = components
                        .iter()
                        .position(|component| component.id == id)
                        .unwrap();
                    translate_component(&mut components[index], 0, 4);
                    legalize_placement(circuit, &nets, &mut components, &priority)?;
                    labels = build_semantic_labels(circuit, &components, &nets)?;
                }
            }
        }
        texts = planned.ok_or_else(|| SchematicError {
            message:
                "cannot allocate nearby non-overlapping annotation blocks within layout budget"
                    .to_string(),
        })?;
        let obstacles: Vec<_> = texts.iter().map(rendered_text_bounds).collect();
        (wires, junctions, crossings, labels) =
            route_schematic(circuit, &components, &nets, labels, &obstacles)?;
        if annotations_need_space(&texts, &components, &labels, &wires) {
            return Err(SchematicError {
                message: "annotation-aware routing did not preserve nearby clear text blocks"
                    .to_string(),
            });
        }
    }
    let connectivity = connectivity_report(
        source_circuit,
        &graph,
        &components,
        &wires,
        &junctions,
        &labels,
        &crossings,
    );
    if !connectivity.verified {
        return Err(SchematicError {
            message: format!(
                "schematic connectivity verification failed: {}",
                connectivity.errors.join("; ")
            ),
        });
    }
    let bounds = schematic_bounds(&components, &texts, &wires, &labels);
    let quality = quality_report(QualityInput {
        circuit,
        graph: &graph,
        supplies: &supplies,
        components: &components,
        texts: &texts,
        nets: &nets,
        wires: &wires,
        labels: &labels,
        crossings: &crossings,
        bounds,
    });
    Ok(Schematic {
        schema_version: SCHEMATIC_SCHEMA_VERSION.to_string(),
        components,
        texts,
        nets,
        wires,
        junctions,
        crossings,
        labels,
        bounds,
        connectivity,
        quality,
    })
}
