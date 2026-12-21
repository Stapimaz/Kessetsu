use crate::ir::{BJTPolarity, ComponentKind, ExternalDeviceFamily, JFETPolarity};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinSide {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogSymbol {
    Resistor,
    Capacitor,
    Inductor,
    Diode,
    Bjt,
    Mosfet,
    OpAmp,
    VoltageSource,
    CurrentSource,
    ModulePort,
    ExternalTwoTerminal,
    Switch,
    Vcvs,
    Vccs,
    Ccvs,
    Cccs,
    Jfet { polarity: JFETPolarity },
}

/// Conservative visible symbol extents in eighths of a schematic grid unit.
/// Include off-axis strokes (capacitor plates, resistor zigzags, source circles)
/// that the logical placement width/height cannot describe.
pub const fn symbol_ink_bounds_eighths(symbol: CatalogSymbol) -> (i32, i32, i32, i32) {
    match symbol {
        CatalogSymbol::Resistor => (0, -3, 16, 3),
        CatalogSymbol::Capacitor | CatalogSymbol::Diode => (0, -4, 16, 4),
        CatalogSymbol::Inductor => (0, -4, 16, 0),
        CatalogSymbol::VoltageSource | CatalogSymbol::CurrentSource => (0, -5, 16, 5),
        CatalogSymbol::Bjt
        | CatalogSymbol::Mosfet
        | CatalogSymbol::Jfet { .. }
        | CatalogSymbol::Switch
        | CatalogSymbol::Vcvs
        | CatalogSymbol::Vccs
        | CatalogSymbol::Ccvs
        | CatalogSymbol::Cccs => (0, 0, 16, 16),
        CatalogSymbol::OpAmp => (0, -8, 24, 24),
        CatalogSymbol::ModulePort => (5, -3, 11, 3),
        CatalogSymbol::ExternalTwoTerminal => (0, -4, 16, 4),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinFlow {
    Passive,
    Input,
    Output,
    Power,
    Reference,
    Conduction,
    Control,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinDefinition {
    pub name: &'static str,
    pub x: i32,
    pub y: i32,
    pub is_signal: bool,
    pub flow: PinFlow,
    pub side: PinSide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComponentDefinition {
    pub symbol: CatalogSymbol,
    pub display_name: &'static str,
    pub spice_prefix: Option<&'static str>,
    pub width: i32,
    pub height: i32,
    pub pins: &'static [PinDefinition],
}

const TWO_PIN: &[PinDefinition] = &[
    PinDefinition {
        name: "p1",
        x: 0,
        y: 0,
        is_signal: false,
        flow: PinFlow::Passive,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "p2",
        x: 2,
        y: 0,
        is_signal: false,
        flow: PinFlow::Passive,
        side: PinSide::Right,
    },
];

const SOURCE_PINS: &[PinDefinition] = &[
    PinDefinition {
        name: "plus",
        x: 0,
        y: 0,
        is_signal: false,
        flow: PinFlow::Output,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "minus",
        x: 2,
        y: 0,
        is_signal: false,
        flow: PinFlow::Reference,
        side: PinSide::Right,
    },
];

const BJT_NPN_PINS: &[PinDefinition] = &[
    PinDefinition {
        name: "c",
        x: 2,
        y: 0,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Top,
    },
    PinDefinition {
        name: "b",
        x: 0,
        y: 1,
        is_signal: true,
        flow: PinFlow::Input,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "e",
        x: 2,
        y: 2,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Bottom,
    },
];

const BJT_PNP_PINS: &[PinDefinition] = &[
    PinDefinition {
        name: "c",
        x: 2,
        y: 2,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Bottom,
    },
    PinDefinition {
        name: "b",
        x: 0,
        y: 1,
        is_signal: true,
        flow: PinFlow::Input,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "e",
        x: 2,
        y: 0,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Top,
    },
];

const MOSFET_PINS: &[PinDefinition] = &[
    PinDefinition {
        name: "d",
        x: 2,
        y: 0,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Top,
    },
    PinDefinition {
        name: "g",
        x: 0,
        y: 1,
        is_signal: true,
        flow: PinFlow::Input,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "s",
        x: 2,
        y: 2,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Bottom,
    },
    PinDefinition {
        name: "b",
        x: 2,
        y: 1,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Right,
    },
];

pub const JFET_PINS: &[PinDefinition] = &[
    PinDefinition {
        name: "d",
        x: 2,
        y: 0,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Top,
    },
    PinDefinition {
        name: "g",
        x: 0,
        y: 1,
        is_signal: true,
        flow: PinFlow::Control,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "s",
        x: 2,
        y: 2,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Bottom,
    },
];

pub const JFET_NJF_SPEC: ComponentDefinition = ComponentDefinition {
    symbol: CatalogSymbol::Jfet {
        polarity: JFETPolarity::NJF,
    },
    display_name: "jfet",
    spice_prefix: Some("J"),
    width: 2,
    height: 2,
    pins: JFET_PINS,
};

pub const JFET_PJF_SPEC: ComponentDefinition = ComponentDefinition {
    symbol: CatalogSymbol::Jfet {
        polarity: JFETPolarity::PJF,
    },
    display_name: "jfet",
    spice_prefix: Some("J"),
    width: 2,
    height: 2,
    pins: JFET_PINS,
};

const OPAMP_PINS: &[PinDefinition] = &[
    PinDefinition {
        name: "in_p",
        x: 0,
        y: 0,
        is_signal: true,
        flow: PinFlow::Input,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "in_n",
        x: 0,
        y: 2,
        is_signal: true,
        flow: PinFlow::Input,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "vcc",
        x: 1,
        y: -1,
        is_signal: false,
        flow: PinFlow::Power,
        side: PinSide::Top,
    },
    PinDefinition {
        name: "vee",
        x: 1,
        y: 3,
        is_signal: false,
        flow: PinFlow::Power,
        side: PinSide::Bottom,
    },
    PinDefinition {
        name: "out",
        x: 3,
        y: 1,
        is_signal: false,
        flow: PinFlow::Output,
        side: PinSide::Right,
    },
];

const MODULE_PORT_PINS: &[PinDefinition] = &[];

const DEPENDENT_SOURCE_PINS: &[PinDefinition] = &[
    PinDefinition {
        name: "ctrl_p",
        x: 0,
        y: 0,
        is_signal: true,
        flow: PinFlow::Input,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "ctrl_n",
        x: 0,
        y: 2,
        is_signal: false,
        flow: PinFlow::Reference,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "p_out",
        x: 2,
        y: 0,
        is_signal: false,
        flow: PinFlow::Output,
        side: PinSide::Right,
    },
    PinDefinition {
        name: "n_out",
        x: 2,
        y: 2,
        is_signal: false,
        flow: PinFlow::Reference,
        side: PinSide::Right,
    },
];

const SWITCH_PINS: &[PinDefinition] = &[
    PinDefinition {
        name: "p1",
        x: 2,
        y: 0,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Right,
    },
    PinDefinition {
        name: "p2",
        x: 2,
        y: 2,
        is_signal: false,
        flow: PinFlow::Conduction,
        side: PinSide::Right,
    },
    PinDefinition {
        name: "ctrl_p",
        x: 0,
        y: 0,
        is_signal: true,
        flow: PinFlow::Input,
        side: PinSide::Left,
    },
    PinDefinition {
        name: "ctrl_n",
        x: 0,
        y: 2,
        is_signal: false,
        flow: PinFlow::Reference,
        side: PinSide::Left,
    },
];

pub fn component_definition(kind: &ComponentKind) -> ComponentDefinition {
    match kind {
        ComponentKind::Resistor => {
            definition(CatalogSymbol::Resistor, "Resistor", "R", 2, 1, TWO_PIN)
        }
        ComponentKind::Capacitor => {
            definition(CatalogSymbol::Capacitor, "Capacitor", "C", 2, 1, TWO_PIN)
        }
        ComponentKind::Inductor => {
            definition(CatalogSymbol::Inductor, "Inductor", "L", 2, 1, TWO_PIN)
        }
        ComponentKind::Diode => definition(CatalogSymbol::Diode, "Diode", "D", 2, 1, TWO_PIN),
        ComponentKind::BJT(BJTPolarity::NPN) => {
            definition(CatalogSymbol::Bjt, "Transistor", "Q", 2, 2, BJT_NPN_PINS)
        }
        ComponentKind::BJT(BJTPolarity::PNP) => {
            definition(CatalogSymbol::Bjt, "Transistor", "Q", 2, 2, BJT_PNP_PINS)
        }
        ComponentKind::MOSFET(_) => {
            definition(CatalogSymbol::Mosfet, "Mosfet", "M", 2, 2, MOSFET_PINS)
        }
        ComponentKind::JFET(polarity) => match polarity {
            JFETPolarity::NJF => JFET_NJF_SPEC,
            JFETPolarity::PJF => JFET_PJF_SPEC,
        },
        ComponentKind::OpAmp => definition(CatalogSymbol::OpAmp, "OpAmp", "X", 3, 3, OPAMP_PINS),
        ComponentKind::ExternalDevice(ExternalDeviceFamily::Comparator) => {
            definition(CatalogSymbol::OpAmp, "Comparator", "X", 3, 3, OPAMP_PINS)
        }
        ComponentKind::ExternalDevice(ExternalDeviceFamily::TwoTerminal) => definition(
            CatalogSymbol::ExternalTwoTerminal,
            "ExternalDevice",
            "X",
            2,
            1,
            TWO_PIN,
        ),
        ComponentKind::VoltageSource => definition(
            CatalogSymbol::VoltageSource,
            "Source",
            "V",
            2,
            1,
            SOURCE_PINS,
        ),
        ComponentKind::CurrentSource => definition(
            CatalogSymbol::CurrentSource,
            "CurrentSource",
            "I",
            2,
            1,
            SOURCE_PINS,
        ),
        ComponentKind::ModulePort => ComponentDefinition {
            symbol: CatalogSymbol::ModulePort,
            display_name: "ModulePort",
            spice_prefix: None,
            width: 2,
            height: 2,
            pins: MODULE_PORT_PINS,
        },
        ComponentKind::Switch => {
            definition(CatalogSymbol::Switch, "Switch", "S", 2, 2, SWITCH_PINS)
        }
        ComponentKind::Vcvs => definition(
            CatalogSymbol::Vcvs,
            "Vcvs",
            "E",
            2,
            2,
            DEPENDENT_SOURCE_PINS,
        ),
        ComponentKind::Vccs => definition(
            CatalogSymbol::Vccs,
            "Vccs",
            "G",
            2,
            2,
            DEPENDENT_SOURCE_PINS,
        ),
        ComponentKind::Ccvs => definition(
            CatalogSymbol::Ccvs,
            "Ccvs",
            "H",
            2,
            2,
            DEPENDENT_SOURCE_PINS,
        ),
        ComponentKind::Cccs => definition(
            CatalogSymbol::Cccs,
            "Cccs",
            "F",
            2,
            2,
            DEPENDENT_SOURCE_PINS,
        ),
    }
}

fn definition(
    symbol: CatalogSymbol,
    display_name: &'static str,
    spice_prefix: &'static str,
    width: i32,
    height: i32,
    pins: &'static [PinDefinition],
) -> ComponentDefinition {
    ComponentDefinition {
        symbol,
        display_name,
        spice_prefix: Some(spice_prefix),
        width,
        height,
        pins,
    }
}

pub fn through_pin(kind: &ComponentKind, entry_pin: &str) -> Option<&'static str> {
    match kind {
        ComponentKind::Resistor
        | ComponentKind::Capacitor
        | ComponentKind::Inductor
        | ComponentKind::Diode
        | ComponentKind::ExternalDevice(ExternalDeviceFamily::TwoTerminal) => match entry_pin {
            "p1" => Some("p2"),
            "p2" => Some("p1"),
            _ => None,
        },
        ComponentKind::VoltageSource | ComponentKind::CurrentSource => match entry_pin {
            "plus" => Some("minus"),
            "minus" => Some("plus"),
            _ => None,
        },
        ComponentKind::BJT(_) => match entry_pin {
            "c" => Some("e"),
            "e" => Some("c"),
            "b" => Some("c"),
            _ => None,
        },
        ComponentKind::MOSFET(_) => match entry_pin {
            "d" => Some("s"),
            "s" => Some("d"),
            "g" => Some("d"),
            _ => None,
        },
        ComponentKind::JFET(_) => match entry_pin {
            "d" => Some("s"),
            "s" => Some("d"),
            "g" => Some("d"),
            _ => None,
        },
        ComponentKind::OpAmp | ComponentKind::ExternalDevice(ExternalDeviceFamily::Comparator) => {
            match entry_pin {
                "vcc" => Some("vee"),
                "vee" => Some("vcc"),
                "in_p" | "in_n" | "out" => Some("out"),
                _ => None,
            }
        }
        ComponentKind::Vcvs | ComponentKind::Vccs | ComponentKind::Ccvs | ComponentKind::Cccs => {
            match entry_pin {
                "p_out" => Some("n_out"),
                "n_out" => Some("p_out"),
                "ctrl_p" => Some("ctrl_n"),
                "ctrl_n" => Some("ctrl_p"),
                _ => None,
            }
        }
        ComponentKind::Switch => match entry_pin {
            "p1" => Some("p2"),
            "p2" => Some("p1"),
            "ctrl_p" => Some("ctrl_n"),
            "ctrl_n" => Some("ctrl_p"),
            _ => None,
        },
        ComponentKind::ModulePort => None,
    }
}

pub fn is_valid_pin(kind: &ComponentKind, pin: &str) -> bool {
    kind == &ComponentKind::ModulePort
        || component_definition(kind)
            .pins
            .iter()
            .any(|definition| definition.name == pin)
}

pub fn is_signal_pin(kind: &ComponentKind, pin: &str) -> bool {
    component_definition(kind)
        .pins
        .iter()
        .any(|definition| definition.name == pin && definition.is_signal)
}

/// The `.kess` keyword that declares a component kind.
pub fn source_keyword(kind: &ComponentKind) -> &'static str {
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
