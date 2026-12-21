use crate::component::{component_definition, is_valid_pin};
use crate::graph::{NetId, NetlistGraph};
use crate::ir::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct ErcDiagnostic {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    pub component: Option<String>,
    pub pin: Option<String>,
}

pub fn check_rules(circuit: &CircuitIR, graph: &NetlistGraph) -> Vec<ErcDiagnostic> {
    let mut errors = Vec::new();
    let mut declared = HashSet::new();

    // 1. Duplicate declaration check (KES-E001)
    for comp in &circuit.components {
        if !declared.insert(comp.id.clone()) {
            errors.push(ErcDiagnostic {
                code: "KES-E001".to_string(),
                severity: Severity::Error,
                message: format!("Duplicate component declaration: {}", comp.id),
                component: Some(comp.id.clone()),
                pin: None,
            });
        }
    }

    let mut coupling_names = HashSet::new();
    for coupling in &circuit.couplings {
        if declared.contains(&coupling.name) || !coupling_names.insert(coupling.name.clone()) {
            errors.push(ErcDiagnostic {
                code: "KES-E001".to_string(),
                severity: Severity::Error,
                message: format!(
                    "Duplicate component or coupling declaration: {}",
                    coupling.name
                ),
                component: Some(coupling.name.clone()),
                pin: None,
            });
        }
        for ind in &coupling.inductors {
            if !declared.contains(ind) {
                errors.push(ErcDiagnostic {
                    code: "KES-E002".to_string(),
                    severity: Severity::Error,
                    message: format!("Coupling refers to undeclared inductor: {ind}"),
                    component: Some(coupling.name.clone()),
                    pin: Some(ind.clone()),
                });
            } else if let Some(comp) = circuit.components.iter().find(|c| &c.id == ind)
                && !matches!(comp.kind, ComponentKind::Inductor)
            {
                errors.push(ErcDiagnostic {
                    code: "KES-C001".to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Coupling refers to component '{ind}' which is not an inductor"
                    ),
                    component: Some(coupling.name.clone()),
                    pin: Some(ind.clone()),
                });
            }
        }
    }

    let mut declared_nets = HashSet::new();
    for net in &circuit.nets {
        if !declared_nets.insert(net) {
            errors.push(ErcDiagnostic {
                code: "KES-E009".to_string(),
                severity: Severity::Error,
                message: format!("Duplicate net declaration: {net}"),
                component: None,
                pin: Some(net.clone()),
            });
        }
        if declared.contains(net) {
            errors.push(ErcDiagnostic {
                code: "KES-E006".to_string(),
                severity: Severity::Error,
                message: format!(
                    "Namespace collision: '{net}' is declared as both a component and a net."
                ),
                component: Some(net.clone()),
                pin: Some(net.clone()),
            });
        }
    }

    // 2. Undefined component check (KES-E002)
    for conn in &circuit.connections {
        for p in &conn.pins {
            if !p.component.is_empty() && !declared.contains(&p.component) {
                errors.push(ErcDiagnostic {
                    code: "KES-E002".to_string(),
                    severity: Severity::Error,
                    message: format!("Connection refers to undeclared component: {}", p.component),
                    component: Some(p.component.clone()),
                    pin: Some(p.pin.clone()),
                });
            }
        }
    }

    // 3. Invalid component pin check (KES-E005), including declared module ports.
    for conn in &circuit.connections {
        for pin in &conn.pins {
            if pin.component.is_empty() {
                continue;
            }
            if let Some(component) = circuit
                .components
                .iter()
                .find(|component| component.id == pin.component)
                && (!is_valid_pin(&component.kind, &pin.pin)
                    || matches!(&component.parameters, crate::ir::ComponentParams::ModulePort { pins, .. } if !pins.contains(&pin.pin)))
            {
                errors.push(ErcDiagnostic {
                    code: "KES-E005".to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Invalid pin reference: {}.{} does not exist.",
                        pin.component, pin.pin
                    ),
                    component: Some(pin.component.clone()),
                    pin: Some(pin.pin.clone()),
                });
            }
        }
    }

    // 4. Floating Pin Check (KES-E003)
    for comp in &circuit.components {
        for pin in component_definition(&comp.kind).pins {
            if matches!(comp.kind, ComponentKind::MOSFET(_))
                && pin.name == "b"
                && graph.get_net(&comp.id, "b").is_none()
            {
                continue;
            }
            if graph.get_net(&comp.id, pin.name).is_none() {
                errors.push(ErcDiagnostic {
                    code: "KES-E003".to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Floating Pin: {}.{} is not connected to anything.",
                        comp.id, pin.name
                    ),
                    component: Some(comp.id.clone()),
                    pin: Some(pin.name.to_string()),
                });
            }
        }
    }

    // 5. Short Circuit Check (Direct short across a power source) (KES-E004)
    for comp in &circuit.components {
        if comp.kind == ComponentKind::VoltageSource {
            let net1 = graph.get_net(&comp.id, "plus");
            let net2 = graph.get_net(&comp.id, "minus");

            if net1.is_some() && net1 == net2 {
                errors.push(ErcDiagnostic {
                    code: "KES-E004".to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "CRITICAL SHORT CIRCUIT: Source {} plus and minus are connected together!",
                        comp.id
                    ),
                    component: Some(comp.id.clone()),
                    pin: None,
                });
            }
        }
        if matches!(comp.kind, ComponentKind::Vcvs | ComponentKind::Ccvs) {
            let p_out = graph.get_net(&comp.id, "p_out");
            let n_out = graph.get_net(&comp.id, "n_out");
            if p_out.is_some() && p_out == n_out {
                errors.push(ErcDiagnostic {
                    code: "KES-E004".to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Controlled voltage source '{}' has its output pins (p_out, n_out) shorted together.",
                        comp.id
                    ),
                    component: Some(comp.id.clone()),
                    pin: None,
                });
            }
        }
        if matches!(comp.kind, ComponentKind::Ccvs | ComponentKind::Cccs) {
            let ctrl_p = graph.get_net(&comp.id, "ctrl_p");
            let ctrl_n = graph.get_net(&comp.id, "ctrl_n");
            if ctrl_p.is_some() && ctrl_p == ctrl_n {
                errors.push(ErcDiagnostic {
                    code: "KES-E004".to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "Current-controlled source '{}' has its current-sense pins (ctrl_p, ctrl_n) shorted together.",
                        comp.id
                    ),
                    component: Some(comp.id.clone()),
                    pin: None,
                });
            }
        }
    }

    // 6. A physical net may have at most one user-facing name (KES-E007).
    for conflict in &graph.net_name_conflicts {
        errors.push(ErcDiagnostic {
            code: "KES-E007".to_string(),
            severity: Severity::Error,
            message: format!(
                "Conflicting user net names refer to the same physical net: {}.",
                conflict.names.join(", ")
            ),
            component: None,
            pin: conflict.names.first().cloned(),
        });
    }

    // 7. Ground selection remains deterministic for diagnostics, but ambiguity
    // is an error until the source explicitly names a single GND net (KES-E008).
    if graph.ground_candidates.len() > 1 {
        errors.push(ErcDiagnostic {
            code: "KES-E008".to_string(),
            severity: Severity::Error,
            message: format!(
                "Ambiguous {} ground candidates: {}. Connect the intended reference to a single explicit 'net GND'.",
                if graph.ground_is_explicit {
                    "explicit"
                } else {
                    "source-minus"
                },
                graph.ground_candidates.join(", ")
            ),
            component: None,
            pin: graph.ground_candidates.first().cloned(),
        });
    }

    // 8. Node initial conditions validation.
    let mut known_nets_lower: HashSet<String> = circuit
        .nets
        .iter()
        .map(|net| net.to_ascii_lowercase())
        .collect();
    for conn in &circuit.connections {
        for pin in &conn.pins {
            if pin.component.is_empty() {
                known_nets_lower.insert(pin.pin.to_ascii_lowercase());
            }
        }
    }
    let mut seen_initial_nets = HashSet::new();
    for ic in &circuit.initial_conditions {
        if !ic.voltage.is_finite() {
            errors.push(ErcDiagnostic {
                code: "KES-E015".to_string(),
                severity: Severity::Error,
                message: format!(
                    "Initial condition voltage for net '{}' must be finite.",
                    ic.net
                ),
                component: None,
                pin: Some(ic.net.clone()),
            });
        }
        if ic.net == "0" || ic.net.eq_ignore_ascii_case("gnd") {
            errors.push(ErcDiagnostic {
                code: "KES-E015".to_string(),
                severity: Severity::Error,
                message: format!("Cannot set initial condition on ground net '{}'.", ic.net),
                component: None,
                pin: Some(ic.net.clone()),
            });
            continue;
        }
        let lower_net = ic.net.to_ascii_lowercase();
        if !seen_initial_nets.insert(lower_net.clone()) {
            errors.push(ErcDiagnostic {
                code: "KES-E013".to_string(),
                severity: Severity::Error,
                message: format!("Duplicate initial condition for net '{}'.", ic.net),
                component: None,
                pin: Some(ic.net.clone()),
            });
        }
        if !known_nets_lower.contains(&lower_net) {
            errors.push(ErcDiagnostic {
                code: "KES-E014".to_string(),
                severity: Severity::Error,
                message: format!(
                    "Initial condition references undeclared or unconnected net '{}'.",
                    ic.net
                ),
                component: None,
                pin: Some(ic.net.clone()),
            });
        }
    }

    // 8b. Physical resistors, capacitors and inductors are positive (KES-E016).
    // Negative values simulate, but they inject energy no real part provides.
    for comp in &circuit.components {
        if matches!(
            comp.kind,
            ComponentKind::Resistor | ComponentKind::Capacitor | ComponentKind::Inductor
        ) && let ComponentParams::TwoPinPassive { value } = &comp.parameters
            && value.value <= 0.0
        {
            errors.push(ErcDiagnostic {
                code: "KES-E016".to_string(),
                severity: Severity::Warning,
                message: format!(
                    "{} has a non-positive value ({}); physical resistors, capacitors and inductors are positive, and a negative element can supply energy no real part provides.",
                    comp.id, value.value
                ),
                component: Some(comp.id.clone()),
                pin: None,
            });
        }
    }

    // 9. Structural solvability (KES-E010..E012). Only meaningful for an
    // otherwise valid graph: undeclared parts, floating pins or ambiguous
    // grounds would make these findings redundant noise.
    if !errors
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        check_structure(circuit, graph, &mut errors);
    }

    errors.sort_by(|left, right| {
        left.code
            .cmp(&right.code)
            .then(left.component.cmp(&right.component))
            .then(left.pin.cmp(&right.pin))
            .then(left.message.cmp(&right.message))
    });

    errors
}

/// How a component's terminals behave in a DC operating-point (MNA) solution.
struct DcTopology {
    /// Pin groups joined by a finite DC conductance or an explicit branch.
    conductive: &'static [&'static [&'static str]],
    /// Branches that fix the voltage between two pins at DC: independent and
    /// controlled voltage sources, current-sense branches and inductors.
    voltage_defined: &'static [(&'static str, &'static str)],
    /// Specific pins that carry an internal DC reference to ground (for example
    /// the voltage-driven `out` terminal of built-in and typed op-amp
    /// macromodels, whose `in_p`/`in_n`/`vcc`/`vee` pins are high-impedance).
    grounded_pins: &'static [&'static str],
    /// Opaque external subcircuits whose internals are invisible to ERC, so
    /// every pin is assumed to provide its own DC reference.
    opaque: bool,
}

const NO_GROUPS: &[&[&str]] = &[];
const NO_BRANCHES: &[(&str, &str)] = &[];
const NO_PINS: &[&str] = &[];

fn dc_topology(comp: &IRComponent) -> DcTopology {
    let topology = |conductive, voltage_defined, grounded_pins, opaque| DcTopology {
        conductive,
        voltage_defined,
        grounded_pins,
        opaque,
    };
    match &comp.kind {
        ComponentKind::Resistor | ComponentKind::Diode | ComponentKind::Switch => {
            topology(&[&["p1", "p2"]], NO_BRANCHES, NO_PINS, false)
        }
        ComponentKind::Inductor => topology(&[&["p1", "p2"]], &[("p1", "p2")][..], NO_PINS, false),
        ComponentKind::Capacitor
        | ComponentKind::CurrentSource
        | ComponentKind::Vccs
        | ComponentKind::ModulePort => topology(NO_GROUPS, NO_BRANCHES, NO_PINS, false),
        ComponentKind::BJT(_) => topology(&[&["c", "b", "e"]], NO_BRANCHES, NO_PINS, false),
        // The insulated gate has no DC path; the bulk defaults to the source.
        ComponentKind::MOSFET(_) => topology(&[&["d", "s", "b"]], NO_BRANCHES, NO_PINS, false),
        ComponentKind::JFET(_) => topology(&[&["d", "g", "s"]], NO_BRANCHES, NO_PINS, false),
        ComponentKind::OpAmp => {
            let is_external = comp.model.as_ref().is_some_and(|model| {
                matches!(model.source, ModelSource::External)
                    || matches!(model.definition, ModelDefinition::ExternalSubcircuit { .. })
            });
            if is_external {
                topology(NO_GROUPS, NO_BRANCHES, NO_PINS, true)
            } else {
                // Built-in, package, and typed `subcircuit opamp` models only
                // provide a DC path on `out`; `in_p`, `in_n`, `vcc` and `vee`
                // are high-impedance sensed nodes.
                topology(NO_GROUPS, NO_BRANCHES, &["out"], false)
            }
        }
        ComponentKind::ExternalDevice(_) => topology(NO_GROUPS, NO_BRANCHES, NO_PINS, true),
        ComponentKind::VoltageSource => topology(
            &[&["plus", "minus"]],
            &[("plus", "minus")][..],
            NO_PINS,
            false,
        ),
        ComponentKind::Vcvs => topology(
            &[&["p_out", "n_out"]],
            &[("p_out", "n_out")][..],
            NO_PINS,
            false,
        ),
        ComponentKind::Ccvs => topology(
            &[&["p_out", "n_out"], &["ctrl_p", "ctrl_n"]],
            &[("p_out", "n_out"), ("ctrl_p", "ctrl_n")][..],
            NO_PINS,
            false,
        ),
        ComponentKind::Cccs => topology(
            &[&["ctrl_p", "ctrl_n"]],
            &[("ctrl_p", "ctrl_n")][..],
            NO_PINS,
            false,
        ),
    }
}

#[derive(Default)]
struct NetSets {
    parent: HashMap<NetId, NetId>,
}

impl NetSets {
    fn find(&mut self, net: NetId) -> NetId {
        let parent = *self.parent.entry(net).or_insert(net);
        if parent == net {
            return net;
        }
        let root = self.find(parent);
        self.parent.insert(net, root);
        root
    }

    fn union(&mut self, left: NetId, right: NetId) {
        let (left, right) = (self.find(left), self.find(right));
        if left != right {
            // The smaller id stays root, so ground (0) is always a root.
            let (root, child) = if left < right {
                (left, right)
            } else {
                (right, left)
            };
            self.parent.insert(child, root);
        }
    }
}

const MAX_LISTED_PINS: usize = 4;

fn describe_net(circuit: &CircuitIR, graph: &NetlistGraph, net: NetId, pins: &[String]) -> String {
    let name = graph.get_net_name(net);
    let listed = pins
        .iter()
        .take(MAX_LISTED_PINS)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let more = if pins.len() > MAX_LISTED_PINS {
        format!(", +{} more", pins.len() - MAX_LISTED_PINS)
    } else {
        String::new()
    };
    if circuit.nets.iter().any(|declared| declared == &name) {
        format!("net {name} ({listed}{more})")
    } else {
        format!("the unnamed net at {listed}{more}")
    }
}

/// Component ids on the already-recorded voltage-defined path between two nets.
fn voltage_path(
    adjacency: &HashMap<NetId, Vec<(NetId, String)>>,
    from: NetId,
    to: NetId,
) -> Vec<String> {
    let mut previous: HashMap<NetId, (NetId, String)> = HashMap::new();
    let mut queue = VecDeque::from([from]);
    let mut seen = HashSet::from([from]);
    while let Some(net) = queue.pop_front() {
        if net == to {
            break;
        }
        for (next, component) in adjacency.get(&net).into_iter().flatten() {
            if seen.insert(*next) {
                previous.insert(*next, (net, component.clone()));
                queue.push_back(*next);
            }
        }
    }
    let mut path = Vec::new();
    let mut cursor = to;
    while let Some((net, component)) = previous.get(&cursor) {
        path.push(component.clone());
        cursor = *net;
    }
    path.reverse();
    path
}

fn copy_severity(severity: &Severity) -> Severity {
    match severity {
        Severity::Error => Severity::Error,
        Severity::Warning => Severity::Warning,
        Severity::Info => Severity::Info,
    }
}

/// Topology checks that predict a structurally singular DC solution before
/// Ngspice runs: nets without any DC path to ground (KES-E010), loops of
/// voltage-defined branches (KES-E011) and nets touching one pin (KES-E012).
fn check_structure(circuit: &CircuitIR, graph: &NetlistGraph, errors: &mut Vec<ErcDiagnostic>) {
    // A structurally singular DC solution is undefined. Ngspice may still
    // return numbers through its pseudo-transient fallback, but they are ramp
    // artifacts (e.g. 1 mA into an isolated 1 uF reads 10 mV). That is fatal
    // when an analysis reports DC values, or when AC linearizes nonlinear
    // devices around that undefined bias point. Linear AC-only and UIC
    // transient circuits do not depend on it, so they only get a warning.
    let reports_dc_values = circuit.analyses.iter().any(|analysis| match analysis {
        Analysis::OperatingPoint | Analysis::DcSweep { .. } => true,
        Analysis::Transient {
            use_initial_conditions,
            ..
        } => !use_initial_conditions,
        Analysis::Ac { .. } => false,
    });
    let has_ac = circuit
        .analyses
        .iter()
        .any(|analysis| matches!(analysis, Analysis::Ac { .. }));
    let has_nonlinear_device = circuit.components.iter().any(|comp| {
        matches!(
            comp.kind,
            ComponentKind::Diode
                | ComponentKind::BJT(_)
                | ComponentKind::MOSFET(_)
                | ComponentKind::JFET(_)
                | ComponentKind::Switch
                | ComponentKind::OpAmp
                | ComponentKind::ExternalDevice(_)
        )
    });
    let solvability = if reports_dc_values || (has_ac && has_nonlinear_device) {
        Severity::Error
    } else {
        Severity::Warning
    };

    let mut net_pins: BTreeMap<NetId, Vec<String>> = BTreeMap::new();
    let mut dc = NetSets::default();
    let mut grounded = vec![NetId::GROUND];
    let mut voltage_sets = NetSets::default();
    let mut voltage_adjacency: HashMap<NetId, Vec<(NetId, String)>> = HashMap::new();

    for comp in &circuit.components {
        if comp.kind == ComponentKind::ModulePort {
            continue;
        }
        let topology = dc_topology(comp);
        for pin in component_definition(&comp.kind).pins {
            if let Some(net) = graph.get_net(&comp.id, pin.name) {
                net_pins
                    .entry(net)
                    .or_default()
                    .push(format!("{}.{}", comp.id, pin.name));
                dc.find(net);
                if topology.opaque || topology.grounded_pins.contains(&pin.name) {
                    grounded.push(net);
                }
            }
        }
        for group in topology.conductive {
            let nets: Vec<NetId> = group
                .iter()
                .filter_map(|pin| graph.get_net(&comp.id, pin))
                .collect();
            for pair in nets.windows(2) {
                dc.union(pair[0], pair[1]);
            }
        }
        for (left, right) in topology.voltage_defined {
            let (Some(left), Some(right)) = (
                graph.get_net(&comp.id, left),
                graph.get_net(&comp.id, right),
            ) else {
                continue;
            };
            if left == right {
                // Shorted sources and controlled outputs are reported as KES-E004.
                if comp.kind == ComponentKind::Inductor {
                    errors.push(ErcDiagnostic {
                        code: "KES-E011".to_string(),
                        severity: copy_severity(&solvability),
                        message: format!(
                            "Inductor {} has both terminals on the same net, so its DC branch current is undefined. Remove it or connect it across two different nets.",
                            comp.id
                        ),
                        component: Some(comp.id.clone()),
                        pin: None,
                    });
                }
                continue;
            }
            if voltage_sets.find(left) == voltage_sets.find(right) {
                let mut members = voltage_path(&voltage_adjacency, left, right);
                members.push(comp.id.clone());
                errors.push(ErcDiagnostic {
                    code: "KES-E011".to_string(),
                    severity: copy_severity(&solvability),
                    message: format!(
                        "Voltage-defined loop: {} form a closed loop of voltage sources, inductors or controlled-source outputs. At DC the loop voltage is over-determined and the loop current undefined (Ngspice either fails with a singular matrix or returns an arbitrary pseudo-transient value). Add series resistance or remove one branch.",
                        members.join(", ")
                    ),
                    component: Some(comp.id.clone()),
                    pin: None,
                });
            } else {
                voltage_sets.union(left, right);
                for (from, to) in [(left, right), (right, left)] {
                    voltage_adjacency
                        .entry(from)
                        .or_default()
                        .push((to, comp.id.clone()));
                }
            }
        }
    }
    for pins in net_pins.values_mut() {
        pins.sort();
    }

    // An initial condition holds its net during the operating-point solve,
    // which gives that net a DC reference.
    for ic in &circuit.initial_conditions {
        let declared = circuit
            .nets
            .iter()
            .find(|net| net.eq_ignore_ascii_case(&ic.net))
            .unwrap_or(&ic.net);
        if let Some(net) = graph.pin_to_net.get(declared) {
            grounded.push(*net);
        }
    }

    let has_ground = net_pins.contains_key(&NetId::GROUND);
    for net in grounded {
        dc.union(net, NetId::GROUND);
    }
    let ground_root = dc.find(NetId::GROUND);
    let mut floating: BTreeMap<NetId, Vec<NetId>> = BTreeMap::new();
    for net in net_pins.keys().copied().collect::<Vec<_>>() {
        let root = dc.find(net);
        if root != ground_root {
            floating.entry(root).or_default().push(net);
        }
    }
    for nets in floating.values() {
        let described = nets
            .iter()
            .map(|net| describe_net(circuit, graph, *net, &net_pins[net]))
            .collect::<Vec<_>>();
        let subject = if described.len() == 1 {
            format!("{} is", described[0])
        } else {
            format!("{} are", described.join("; "))
        };
        let first_pin = &net_pins[&nets[0]][0];
        let message = if has_ground {
            format!(
                "No DC path to ground: {subject} connected to the rest of the circuit only through capacitors, current sources, MOSFET gates, op-amp inputs or controlled-source inputs, so its DC voltage is undefined (Ngspice either fails with a singular matrix or returns an arbitrary pseudo-transient value). Add a DC path such as a large resistor to GND, or for a transient-only integrator use `simulate tran ... uic` or `initial V(net) = ...`."
            )
        } else {
            format!(
                "No DC path to ground: {subject} not connected to any ground reference (the circuit has no connected GND net), so its DC voltage is undefined (Ngspice either fails with a singular matrix or returns an arbitrary pseudo-transient value). Connect a reference node to `net GND`."
            )
        };
        errors.push(ErcDiagnostic {
            code: "KES-E010".to_string(),
            severity: copy_severity(&solvability),
            message,
            component: first_pin.split('.').next().map(str::to_string),
            pin: Some(graph.get_net_name(nets[0])),
        });
    }

    // Module ports are virtual aliases; naming them explains the usual cause
    // of a dangling net: an instance port left unconnected by its caller.
    let mut port_aliases: HashMap<NetId, Vec<String>> = HashMap::new();
    for comp in &circuit.components {
        if let ComponentParams::ModulePort { pins, .. } = &comp.parameters {
            for pin in pins {
                if let Some(net) = graph.get_net(&comp.id, pin) {
                    port_aliases
                        .entry(net)
                        .or_default()
                        .push(format!("{}.{pin}", comp.id));
                }
            }
        }
    }

    for (net, pins) in &net_pins {
        if *net != NetId::GROUND && pins.len() == 1 {
            let message = match port_aliases.get(net) {
                Some(ports) => format!(
                    "Dangling net: module port {} reaches only {}; connect the port where the module is used.",
                    ports.join(", "),
                    pins[0]
                ),
                None => format!(
                    "Dangling net: {} touches only one component pin; nothing else uses it.",
                    describe_net(circuit, graph, *net, pins)
                ),
            };
            errors.push(ErcDiagnostic {
                code: "KES-E012".to_string(),
                severity: Severity::Warning,
                message,
                component: pins[0].split('.').next().map(str::to_string),
                pin: Some(graph.get_net_name(*net)),
            });
        }
    }
}
