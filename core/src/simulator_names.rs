//! Translates Ngspice node and element identifiers back to Kessetsu source names.
//!
//! Ngspice reports problems in its own lowercase netlist vocabulary, for
//! example `singular matrix: check node v_v1#branch` or `check node n_c1_p1`.
//! These helpers append the matching source identities so a user (or an
//! agent) can act on the message without reading the generated netlist.

use crate::component::component_definition;
use crate::graph::{NetId, NetlistGraph};
use crate::ir::{CircuitIR, ComponentKind};
use crate::simulation::SimulationResult;
use std::collections::{BTreeMap, HashMap};

/// Lookup table from lowercase Ngspice identifiers to source descriptions.
pub struct SimulatorNameIndex {
    nets: HashMap<String, String>,
    elements: HashMap<String, String>,
    subcircuits: Vec<(String, String)>,
}

impl SimulatorNameIndex {
    pub fn new(circuit: &CircuitIR, graph: &NetlistGraph) -> Self {
        let mut net_pins: BTreeMap<NetId, Vec<String>> = BTreeMap::new();
        let mut elements = HashMap::new();
        let mut subcircuits = Vec::new();

        for comp in &circuit.components {
            if comp.kind == ComponentKind::ModulePort {
                continue;
            }
            let definition = component_definition(&comp.kind);
            for pin in definition.pins {
                if let Some(net) = graph.get_net(&comp.id, pin.name) {
                    net_pins
                        .entry(net)
                        .or_default()
                        .push(format!("{}.{}", comp.id, pin.name));
                }
            }
            let Some(prefix) = definition.spice_prefix else {
                continue;
            };
            let element = format!("{prefix}_{}", comp.id).to_ascii_lowercase();
            let label = format!("{} {}", source_keyword(&comp.kind), comp.id);
            if prefix == "X" {
                subcircuits.push((format!("{element}."), label.clone()));
            }
            elements.insert(element, label);
            if matches!(comp.kind, ComponentKind::Ccvs | ComponentKind::Cccs) {
                elements.insert(
                    format!("v_sense_{}", comp.id).to_ascii_lowercase(),
                    format!("the current-sense branch of {}", comp.id),
                );
            }
        }

        let mut nets = HashMap::new();
        for (net, mut pins) in net_pins {
            pins.sort();
            let name = graph.get_net_name(net);
            let label = if net == NetId::GROUND {
                "ground".to_string()
            } else if circuit.nets.iter().any(|declared| declared == &name) {
                format!("net {name}")
            } else {
                format!("the unnamed net at {}", pins[0])
            };
            nets.insert(name.to_ascii_lowercase(), label);
        }

        Self {
            nets,
            elements,
            subcircuits,
        }
    }

    /// Describes one Ngspice identifier, if it belongs to this circuit.
    pub fn describe(&self, identifier: &str) -> Option<String> {
        let identifier = identifier
            .trim_matches(|c: char| matches!(c, '(' | ')' | ',' | ':' | ';' | '\'' | '"'))
            .to_ascii_lowercase();
        if identifier.is_empty() {
            return None;
        }
        if let Some(element) = identifier.strip_suffix("#branch") {
            return self
                .elements
                .get(element)
                .map(|label| format!("the branch current of {label}"));
        }
        if let Some(label) = self.nets.get(&identifier) {
            return Some(label.clone());
        }
        if let Some(label) = self.elements.get(&identifier) {
            return Some(label.clone());
        }
        self.subcircuits
            .iter()
            .find(|(prefix, _)| identifier.starts_with(prefix.as_str()))
            .map(|(_, label)| format!("a node inside {label}"))
    }

    /// Returns the message with a `[source: ...]` suffix naming every
    /// recognised identifier, or the original message if none matched.
    pub fn annotate(&self, message: &str) -> String {
        let mut found: Vec<String> = Vec::new();
        for token in message.split_whitespace() {
            if let Some(description) = self.describe(token) {
                let token = token
                    .trim_matches(|c: char| matches!(c, '(' | ')' | ',' | ':' | ';' | '\'' | '"'));
                let entry = format!("{token} = {description}");
                if !found.contains(&entry) {
                    found.push(entry);
                }
            }
        }
        if found.is_empty() || message.contains("[source: ") {
            message.to_string()
        } else {
            format!("{message} [source: {}]", found.join("; "))
        }
    }
}

/// The `.kess` keyword that declares a component kind.
fn source_keyword(kind: &ComponentKind) -> &'static str {
    match kind {
        ComponentKind::Resistor => "resistor",
        ComponentKind::Capacitor => "capacitor",
        ComponentKind::Inductor => "inductor",
        ComponentKind::Diode => "diode",
        ComponentKind::BJT(_) => "transistor",
        ComponentKind::MOSFET(_) => "mosfet",
        ComponentKind::JFET(_) => "jfet",
        ComponentKind::Switch => "switch",
        ComponentKind::OpAmp => "opamp",
        ComponentKind::ExternalDevice(_) => "device",
        ComponentKind::VoltageSource => "source",
        ComponentKind::CurrentSource => "current_source",
        ComponentKind::ModulePort => "module",
        ComponentKind::Vcvs => "vcvs",
        ComponentKind::Vccs => "vccs",
        ComponentKind::Ccvs => "ccvs",
        ComponentKind::Cccs => "cccs",
    }
}

/// Annotates simulator diagnostics, warnings and errors in place.
pub fn annotate_simulation_names(circuit: &CircuitIR, simulation: &mut SimulationResult) {
    let graph = NetlistGraph::build(circuit);
    let index = SimulatorNameIndex::new(circuit, &graph);
    for diagnostic in &mut simulation.diagnostics {
        diagnostic.message = index.annotate(&diagnostic.message);
    }
    for message in simulation
        .warnings
        .iter_mut()
        .chain(simulation.errors.iter_mut())
    {
        *message = index.annotate(message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::{CompileOptions, compile_source};

    fn index_for(source: &str) -> SimulatorNameIndex {
        let report = compile_source(source, CompileOptions::default());
        let circuit = report.ir.expect("circuit compiles");
        let graph = NetlistGraph::build(&circuit);
        SimulatorNameIndex::new(&circuit, &graph)
    }

    const DIVIDER: &str = "\
net GND
net MID
source V1 5V
resistor R1 1k
resistor R2 1k
capacitor C1 1n
connect V1.plus to R1.p1
connect R1.p2 to MID
connect R2.p1 to MID
connect R2.p2 to GND
connect V1.minus to GND
connect C1.p1 to MID
connect C1.p2 to GND
simulate op
";

    #[test]
    fn maps_user_nets_auto_nets_and_branches() {
        let index = index_for(DIVIDER);
        assert_eq!(
            index.annotate("Warning: singular matrix:  check node mid"),
            "Warning: singular matrix:  check node mid [source: mid = net MID]"
        );
        assert_eq!(
            index.annotate("check node v_v1#branch"),
            "check node v_v1#branch [source: v_v1#branch = the branch current of source V1]"
        );
        assert_eq!(
            index.annotate("check node n_r1_p1"),
            "check node n_r1_p1 [source: n_r1_p1 = the unnamed net at R1.p1]"
        );
    }

    #[test]
    fn leaves_unrelated_messages_unchanged_and_is_idempotent() {
        let index = index_for(DIVIDER);
        let plain = "Note: Starting dynamic gmin stepping";
        assert_eq!(index.annotate(plain), plain);
        let once = index.annotate("check node mid");
        assert_eq!(index.annotate(&once), once);
    }
}
