use crate::component::{CatalogSymbol, PinSide};
use crate::exporter::ExportError;
use crate::ir::{CircuitIR, JFETPolarity, PartRatingKind, PhysicalPartAssignment};
use crate::schematic::{Orientation, Point, Schematic, SchematicComponent, TextAnchor, TextRole};
use crate::schematic_svg::{DiodeVisualKind, bjt_emitter_arrow, diode_visual_kind};
use sha2::{Digest, Sha256};

// Keep canonical layout steps roomy in native EDA tools.  A 100 mil mapping
// made compact circuits electrically correct but crowded their properties and
// pin names; 200 mil preserves the same geometry while matching the visual
// density engineers expect from an editable KiCad schematic.
const GRID_MM: f64 = 5.08;
const PAGE_MARGIN_MM: f64 = 25.4;

fn uuid(seed: &str) -> String {
    let hex = format!("{:x}", Sha256::digest(seed.as_bytes()));
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn quoted(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
    )
}

fn coordinate(value: f64) -> String {
    let rendered = format!("{value:.4}");
    rendered
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

fn point(schematic: &Schematic, value: Point) -> (String, String) {
    (
        coordinate((value.x - schematic.bounds.min.x) as f64 * GRID_MM + PAGE_MARGIN_MM),
        coordinate((value.y - schematic.bounds.min.y) as f64 * GRID_MM + PAGE_MARGIN_MM),
    )
}

fn local_point(component: &SchematicComponent, value: Point) -> (String, String) {
    (
        coordinate((value.x - component.origin.x) as f64 * GRID_MM),
        coordinate(-(value.y - component.origin.y) as f64 * GRID_MM),
    )
}

fn property(name: &str, value: &str, x: &str, y: &str, hidden: bool) -> String {
    format!(
        "      (property {} {} (at {x} {y} 0) (effects (font (size 1.27 1.27)){}))\n",
        quoted(name),
        quoted(value),
        if hidden { " (hide yes)" } else { "" }
    )
}

fn physical_pin_number(
    part: Option<&PhysicalPartAssignment>,
    logical: &str,
    fallback: usize,
) -> String {
    part.and_then(|part| part.pin_map.get(logical))
        .cloned()
        .unwrap_or_else(|| fallback.to_string())
}

fn usable_footprint(part: Option<&PhysicalPartAssignment>) -> &str {
    part.filter(|part| !part.pin_map.is_empty())
        .and_then(|part| part.footprint.as_deref())
        .unwrap_or("")
}

fn is_abstract_source(symbol: CatalogSymbol) -> bool {
    matches!(
        symbol,
        CatalogSymbol::VoltageSource
            | CatalogSymbol::CurrentSource
            | CatalogSymbol::Vcvs
            | CatalogSymbol::Vccs
            | CatalogSymbol::Ccvs
            | CatalogSymbol::Cccs
    )
}

fn show_pin_names(symbol: CatalogSymbol) -> bool {
    matches!(
        symbol,
        CatalogSymbol::OpAmp
            | CatalogSymbol::Bjt
            | CatalogSymbol::Mosfet
            | CatalogSymbol::Jfet { .. }
            | CatalogSymbol::Switch
            | CatalogSymbol::Vcvs
            | CatalogSymbol::Vccs
            | CatalogSymbol::Ccvs
            | CatalogSymbol::Cccs
            | CatalogSymbol::ExternalTwoTerminal
    )
}

fn symbol_width(symbol: CatalogSymbol) -> f64 {
    match symbol {
        CatalogSymbol::OpAmp => 3.0,
        _ => 2.0,
    }
}

fn symbol_xy(component: &SchematicComponent, lx: f64, ly: f64) -> (f64, f64) {
    let lx = if component.mirrored_x {
        symbol_width(component.symbol) - lx
    } else {
        lx
    };
    let (rx, ry) = match component.orientation {
        Orientation::Right => (lx, ly),
        Orientation::Down => (-ly, lx),
        Orientation::Left => (-lx, -ly),
        Orientation::Up => (ly, -lx),
    };
    (rx * GRID_MM, -ry * GRID_MM)
}

fn kicad_polyline(
    component: &SchematicComponent,
    points: &[(f64, f64)],
    stroke_width: f64,
    stroke_type: &str,
    fill_type: &str,
) -> String {
    let pts = points
        .iter()
        .map(|&(lx, ly)| {
            let (kx, ky) = symbol_xy(component, lx, ly);
            format!("(xy {} {})", coordinate(kx), coordinate(ky))
        })
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "        (polyline (pts {pts}) (stroke (width {}) (type {stroke_type})) (fill (type {fill_type})))\n",
        coordinate(stroke_width)
    )
}

fn kicad_circle(
    component: &SchematicComponent,
    cx: f64,
    cy: f64,
    radius_grid: f64,
    stroke_width: f64,
    fill_type: &str,
) -> String {
    let (kx, ky) = symbol_xy(component, cx, cy);
    format!(
        "        (circle (center {} {}) (radius {}) (stroke (width {}) (type default)) (fill (type {fill_type})))\n",
        coordinate(kx),
        coordinate(ky),
        coordinate(radius_grid * GRID_MM),
        coordinate(stroke_width)
    )
}

fn kicad_arc(
    component: &SchematicComponent,
    start: (f64, f64),
    mid: (f64, f64),
    end: (f64, f64),
    stroke_width: f64,
) -> String {
    let (sx, sy) = symbol_xy(component, start.0, start.1);
    let (mx, my) = symbol_xy(component, mid.0, mid.1);
    let (ex, ey) = symbol_xy(component, end.0, end.1);
    format!(
        "        (arc (start {} {}) (mid {} {}) (end {} {}) (stroke (width {}) (type default)) (fill (type none)))\n",
        coordinate(sx),
        coordinate(sy),
        coordinate(mx),
        coordinate(my),
        coordinate(ex),
        coordinate(ey),
        coordinate(stroke_width)
    )
}

fn symbol_graphics(component: &SchematicComponent) -> String {
    let mut out = String::new();
    match component.symbol {
        CatalogSymbol::Resistor => {
            out.push_str(&kicad_polyline(
                component,
                &[
                    (0.0, 0.0),
                    (0.3, 0.0),
                    (0.5, -0.28),
                    (0.75, 0.28),
                    (1.0, -0.28),
                    (1.25, 0.28),
                    (1.5, -0.28),
                    (1.7, 0.0),
                    (2.0, 0.0),
                ],
                0.254,
                "default",
                "none",
            ));
        }
        CatalogSymbol::Capacitor => {
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 0.0), (0.9, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.9, -0.45), (0.9, 0.45)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.1, -0.45), (1.1, 0.45)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.1, 0.0), (2.0, 0.0)],
                0.254,
                "default",
                "none",
            ));
        }
        CatalogSymbol::Inductor => {
            for idx in 0..4 {
                let x0 = idx as f64 * 0.5;
                out.push_str(&kicad_arc(
                    component,
                    (x0, 0.0),
                    (x0 + 0.25, -0.25),
                    (x0 + 0.5, 0.0),
                    0.254,
                ));
            }
        }
        CatalogSymbol::Diode => {
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 0.0), (0.72, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.28, 0.0), (2.0, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.72, -0.42), (1.28, 0.0), (0.72, 0.42), (0.72, -0.42)],
                0.254,
                "default",
                "background",
            ));
            match diode_visual_kind(component) {
                DiodeVisualKind::Standard => {
                    out.push_str(&kicad_polyline(
                        component,
                        &[(1.28, -0.42), (1.28, 0.42)],
                        0.254,
                        "default",
                        "none",
                    ));
                }
                DiodeVisualKind::Zener => {
                    out.push_str(&kicad_polyline(
                        component,
                        &[(1.12, -0.46), (1.28, -0.38), (1.28, 0.38), (1.44, 0.46)],
                        0.254,
                        "default",
                        "none",
                    ));
                }
                DiodeVisualKind::Schottky => {
                    out.push_str(&kicad_polyline(
                        component,
                        &[
                            (1.44, -0.28),
                            (1.44, -0.42),
                            (1.28, -0.42),
                            (1.28, 0.42),
                            (1.12, 0.42),
                            (1.12, 0.28),
                        ],
                        0.254,
                        "default",
                        "none",
                    ));
                }
                DiodeVisualKind::Led => {
                    out.push_str(&kicad_polyline(
                        component,
                        &[(1.28, -0.42), (1.28, 0.42)],
                        0.254,
                        "default",
                        "none",
                    ));
                    for (x0, y0, x1, y1) in [(0.96, -0.34, 1.18, -0.56), (1.16, -0.24, 1.38, -0.46)]
                    {
                        out.push_str(&kicad_polyline(
                            component,
                            &[(x0, y0), (x1, y1)],
                            0.2,
                            "default",
                            "none",
                        ));
                        out.push_str(&kicad_polyline(
                            component,
                            &[(x1 - 0.11, y1), (x1, y1), (x1, y1 + 0.11)],
                            0.2,
                            "default",
                            "none",
                        ));
                    }
                }
            }
        }
        CatalogSymbol::VoltageSource => {
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 0.0), (0.45, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.55, 0.0), (2.0, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_circle(
                component,
                1.0,
                0.0,
                0.55,
                0.254,
                "background",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.59, 0.0), (0.85, 0.0)],
                0.2,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.72, -0.13), (0.72, 0.13)],
                0.2,
                "default",
                "none",
            ));
            let minus_pts = match component.orientation {
                Orientation::Down | Orientation::Up => [(1.28, -0.13), (1.28, 0.13)],
                Orientation::Right | Orientation::Left => [(1.15, 0.0), (1.41, 0.0)],
            };
            out.push_str(&kicad_polyline(
                component, &minus_pts, 0.2, "default", "none",
            ));
        }
        CatalogSymbol::CurrentSource => {
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 0.0), (0.45, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.55, 0.0), (2.0, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_circle(
                component,
                1.0,
                0.0,
                0.55,
                0.254,
                "background",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.72, 0.0), (1.28, 0.0)],
                0.2,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.10, -0.16), (1.28, 0.0), (1.10, 0.16)],
                0.2,
                "default",
                "none",
            ));
        }
        CatalogSymbol::Bjt => {
            let pnp = component.variant.as_deref() == Some("pnp");
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 1.0), (0.72, 1.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.72, 0.45), (0.72, 1.55)],
                0.35,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.72, 0.72), (2.0, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.72, 1.28), (2.0, 2.0)],
                0.254,
                "default",
                "none",
            ));
            let arrow = bjt_emitter_arrow(pnp);
            out.push_str(&kicad_polyline(
                component,
                &[
                    (f64::from(arrow[0].0), f64::from(arrow[0].1)),
                    (f64::from(arrow[1].0), f64::from(arrow[1].1)),
                    (f64::from(arrow[2].0), f64::from(arrow[2].1)),
                    (f64::from(arrow[0].0), f64::from(arrow[0].1)),
                ],
                0.15,
                "default",
                "outline",
            ));
        }
        CatalogSymbol::Mosfet => {
            let has_bulk = component.pins.iter().any(|pin| pin.name == "b");
            let is_pmos = component.variant.as_deref() == Some("pmos");
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 1.0), (0.65, 1.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.65, 0.35), (0.65, 1.65)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.05, 0.48), (1.05, 1.52)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.05, 0.48), (2.0, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.05, 1.52), (2.0, 2.0)],
                0.254,
                "default",
                "none",
            ));
            if has_bulk {
                out.push_str(&kicad_polyline(
                    component,
                    &[(1.05, 1.0), (2.0, 1.0)],
                    0.254,
                    "default",
                    "none",
                ));
            }
            if is_pmos {
                out.push_str(&kicad_circle(
                    component,
                    0.82,
                    1.0,
                    0.12,
                    0.254,
                    "background",
                ));
            }
        }
        CatalogSymbol::Jfet { polarity } => {
            let is_pjf = matches!(polarity, JFETPolarity::PJF)
                || component.variant.as_deref() == Some("pjf");
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 1.0), (1.15, 1.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.15, 0.4), (1.15, 1.6)],
                0.35,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.15, 0.55), (2.0, 0.55), (2.0, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.15, 1.45), (2.0, 1.45), (2.0, 2.0)],
                0.254,
                "default",
                "none",
            ));
            let arrow = if is_pjf {
                [(0.65, 1.0), (0.95, 0.82), (0.95, 1.18), (0.65, 1.0)]
            } else {
                [(0.95, 1.0), (0.65, 0.82), (0.65, 1.18), (0.95, 1.0)]
            };
            out.push_str(&kicad_polyline(
                component, &arrow, 0.15, "default", "outline",
            ));
        }
        CatalogSymbol::OpAmp => {
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 0.0), (0.4, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 2.0), (0.4, 2.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.0, -1.0), (1.0, -0.5)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.0, 3.0), (1.0, 2.5)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(2.6, 1.0), (3.0, 1.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.4, -0.5), (0.4, 2.5), (2.6, 1.0), (0.4, -0.5)],
                0.254,
                "default",
                "background",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.58, 0.28), (0.92, 0.28)],
                0.2,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.75, 0.11), (0.75, 0.45)],
                0.2,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.58, 1.72), (0.92, 1.72)],
                0.2,
                "default",
                "none",
            ));
        }
        CatalogSymbol::Switch => {
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 0.0), (0.35, 0.0), (0.35, 0.55)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 2.0), (0.35, 2.0), (0.35, 1.45)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.27, 0.72), (0.43, 0.72)],
                0.2,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.35, 0.64), (0.35, 0.80)],
                0.2,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.27, 1.28), (0.43, 1.28)],
                0.2,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.35, 1.0), (1.18, 1.0)],
                0.2,
                "dash",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(2.0, 0.0), (1.45, 0.0), (1.45, 0.55)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(2.0, 2.0), (1.45, 2.0), (1.45, 1.45)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.45, 1.45), (1.18, 0.62)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_circle(
                component,
                1.45,
                0.55,
                0.06,
                0.254,
                "background",
            ));
            out.push_str(&kicad_circle(
                component,
                1.45,
                1.45,
                0.06,
                0.254,
                "background",
            ));
        }
        CatalogSymbol::Vcvs | CatalogSymbol::Vccs | CatalogSymbol::Ccvs | CatalogSymbol::Cccs => {
            let is_voltage_controlled =
                matches!(component.symbol, CatalogSymbol::Vcvs | CatalogSymbol::Vccs);
            if is_voltage_controlled {
                out.push_str(&kicad_polyline(
                    component,
                    &[(0.0, 0.0), (0.35, 0.0), (0.35, 0.55)],
                    0.254,
                    "default",
                    "none",
                ));
                out.push_str(&kicad_polyline(
                    component,
                    &[(0.0, 2.0), (0.35, 2.0), (0.35, 1.45)],
                    0.254,
                    "default",
                    "none",
                ));
                out.push_str(&kicad_polyline(
                    component,
                    &[(0.27, 0.72), (0.43, 0.72)],
                    0.2,
                    "default",
                    "none",
                ));
                out.push_str(&kicad_polyline(
                    component,
                    &[(0.35, 0.64), (0.35, 0.80)],
                    0.2,
                    "default",
                    "none",
                ));
                out.push_str(&kicad_polyline(
                    component,
                    &[(0.27, 1.28), (0.43, 1.28)],
                    0.2,
                    "default",
                    "none",
                ));
            } else {
                out.push_str(&kicad_polyline(
                    component,
                    &[(0.0, 0.0), (0.35, 0.0), (0.35, 2.0), (0.0, 2.0)],
                    0.254,
                    "default",
                    "none",
                ));
                out.push_str(&kicad_polyline(
                    component,
                    &[(0.25, 0.88), (0.35, 1.0), (0.45, 0.88)],
                    0.2,
                    "default",
                    "none",
                ));
            }
            out.push_str(&kicad_polyline(
                component,
                &[(1.35, 0.45), (1.35, 0.0), (2.0, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.35, 1.55), (1.35, 2.0), (2.0, 2.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[
                    (1.35, 0.45),
                    (1.85, 1.0),
                    (1.35, 1.55),
                    (0.85, 1.0),
                    (1.35, 0.45),
                ],
                0.254,
                "default",
                "background",
            ));
            let is_voltage_output =
                matches!(component.symbol, CatalogSymbol::Vcvs | CatalogSymbol::Ccvs);
            if is_voltage_output {
                out.push_str(&kicad_polyline(
                    component,
                    &[(1.27, 0.75), (1.43, 0.75)],
                    0.2,
                    "default",
                    "none",
                ));
                out.push_str(&kicad_polyline(
                    component,
                    &[(1.35, 0.67), (1.35, 0.83)],
                    0.2,
                    "default",
                    "none",
                ));
                out.push_str(&kicad_polyline(
                    component,
                    &[(1.27, 1.25), (1.43, 1.25)],
                    0.2,
                    "default",
                    "none",
                ));
            } else {
                out.push_str(&kicad_polyline(
                    component,
                    &[(1.35, 0.72), (1.35, 1.28)],
                    0.2,
                    "default",
                    "none",
                ));
                out.push_str(&kicad_polyline(
                    component,
                    &[(1.25, 1.16), (1.35, 1.28), (1.45, 1.16)],
                    0.2,
                    "default",
                    "none",
                ));
            }
        }
        CatalogSymbol::ExternalTwoTerminal => {
            out.push_str(&kicad_polyline(
                component,
                &[(0.0, 0.0), (0.3, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(1.7, 0.0), (2.0, 0.0)],
                0.254,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[
                    (0.3, -0.4),
                    (1.7, -0.4),
                    (1.7, 0.4),
                    (0.3, 0.4),
                    (0.3, -0.4),
                ],
                0.254,
                "default",
                "background",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.8, -0.2), (1.2, 0.2)],
                0.2,
                "default",
                "none",
            ));
            out.push_str(&kicad_polyline(
                component,
                &[(0.8, 0.2), (1.2, -0.2)],
                0.2,
                "default",
                "none",
            ));
        }
        CatalogSymbol::ModulePort => {
            out.push_str(&kicad_circle(component, 1.0, 0.0, 0.3, 0.254, "background"));
        }
    }
    out
}

fn paper_size(schematic: &Schematic) -> &'static str {
    let width_mm =
        (schematic.bounds.max.x - schematic.bounds.min.x) as f64 * GRID_MM + PAGE_MARGIN_MM * 2.0;
    let height_mm =
        (schematic.bounds.max.y - schematic.bounds.min.y) as f64 * GRID_MM + PAGE_MARGIN_MM * 2.0;
    if width_mm <= 297.0 && height_mm <= 210.0 {
        "A4"
    } else if width_mm <= 420.0 && height_mm <= 297.0 {
        "A3"
    } else if width_mm <= 594.0 && height_mm <= 420.0 {
        "A2"
    } else {
        "A1"
    }
}

fn library_symbol(component: &SchematicComponent, part: Option<&PhysicalPartAssignment>) -> String {
    let name = format!("Kessetsu:NL_{}", component.id);
    let child_name = format!("NL_{}_0_1", component.id);
    let pin_child_name = format!("NL_{}_1_1", component.id);
    let prefix = component
        .reference
        .chars()
        .take_while(|character| character.is_ascii_alphabetic() || *character == '#')
        .collect::<String>();
    let bom_board = if is_abstract_source(component.symbol) {
        "no"
    } else {
        "yes"
    };
    let pin_numbers_line = if part.is_some_and(|p| !p.pin_map.is_empty()) {
        ""
    } else {
        "      (pin_numbers hide)\n"
    };
    let pin_names_line = if show_pin_names(component.symbol) {
        "      (pin_names (offset 1.016))\n"
    } else {
        "      (pin_names (offset 0) hide)\n"
    };
    let mut out = format!(
        "    (symbol {}\n{pin_numbers_line}{pin_names_line}      (exclude_from_sim no)\n      (in_bom {bom_board})\n      (on_board {bom_board})\n",
        quoted(&name)
    );
    out.push_str(&property("Reference", &prefix, "0", "-2.54", false));
    out.push_str(&property("Value", "Kessetsu", "0", "2.54", false));
    out.push_str(&property(
        "Footprint",
        usable_footprint(part),
        "0",
        "0",
        true,
    ));
    out.push_str(&property("Datasheet", "", "0", "0", true));
    out.push_str(&property(
        "Description",
        "Portable symbol generated from canonical Kessetsu Schematic IR",
        "0",
        "0",
        true,
    ));
    out.push_str(&format!(
        "      (symbol {}\n{}      )\n",
        quoted(&child_name),
        symbol_graphics(component)
    ));
    out.push_str(&format!("      (symbol {}\n", quoted(&pin_child_name)));
    for (index, pin) in component.pins.iter().enumerate() {
        let (x, y) = local_point(component, pin.point);
        let angle = match pin.side {
            PinSide::Left => 0,
            PinSide::Right => 180,
            PinSide::Bottom => 90,
            PinSide::Top => 270,
        };
        out.push_str(&format!(
            "        (pin passive line (at {x} {y} {angle}) (length 0) (name {} (effects (font (size 1.27 1.27)))) (number {} (effects (font (size 1.27 1.27)))))\n",
            quoted(&pin.name),
            quoted(&physical_pin_number(part, &pin.name, index + 1))
        ));
    }
    out.push_str("      )\n      (embedded_fonts no)\n    )\n");
    out
}

fn instance(
    schematic: &Schematic,
    component: &SchematicComponent,
    root_uuid: &str,
    part: Option<&PhysicalPartAssignment>,
) -> String {
    let (x, y) = point(schematic, component.origin);
    let instance_uuid = uuid(&format!("kicad:component:{}", component.id));
    let lib_id = format!("Kessetsu:NL_{}", component.id);
    let value = component
        .value
        .as_deref()
        .or(component.model.as_deref())
        .unwrap_or("Kessetsu");
    let bom_board = if is_abstract_source(component.symbol) {
        "no"
    } else {
        "yes"
    };
    let mut out = format!(
        "  (symbol (lib_id {}) (at {x} {y} 0) (unit 1) (exclude_from_sim no) (in_bom {bom_board}) (on_board {bom_board}) (dnp no) (uuid {})\n",
        quoted(&lib_id),
        quoted(&instance_uuid)
    );
    for (name, content, role) in [
        (
            "Reference",
            component.reference.as_str(),
            TextRole::Reference,
        ),
        ("Value", value, TextRole::Value),
    ] {
        if let Some(text) = schematic.texts.iter().find(|text| {
            text.component == component.id
                && (text.role == role || (role == TextRole::Value && text.role == TextRole::Model))
        }) {
            let tx = coordinate(
                (text.point.x as f64 + text.offset_eighths.x as f64 / 8.0
                    - schematic.bounds.min.x as f64)
                    * GRID_MM
                    + PAGE_MARGIN_MM,
            );
            let ty = coordinate(
                (text.point.y as f64 + text.offset_eighths.y as f64 / 8.0
                    - schematic.bounds.min.y as f64)
                    * GRID_MM
                    + PAGE_MARGIN_MM,
            );
            let justify = match text.anchor {
                TextAnchor::Start => "left bottom",
                TextAnchor::Middle => "bottom",
                TextAnchor::End => "right bottom",
            };
            out.push_str(&format!("    (property {} {} (at {tx} {ty} 0) (effects (font (size 1.27 1.27)) (justify {justify})))\n", quoted(name),quoted(content)));
        } else {
            // Automatically selected generic models are intentionally omitted
            // from visible canonical annotations. Retain the Value property
            // as editable data, without putting an unplanned caption on the
            // symbol body in the native schematic.
            out.push_str(&property(name, content, &x, &y, role == TextRole::Value));
        }
    }
    out.push_str(&property("Footprint", usable_footprint(part), &x, &y, true));
    out.push_str(&property("Datasheet", "", &x, &y, true));
    out.push_str(&property(
        "Description",
        "Generated by Kessetsu",
        &x,
        &y,
        true,
    ));
    if let Some(part) = part {
        if let Some(manufacturer) = &part.manufacturer {
            out.push_str(&property("Manufacturer", manufacturer, &x, &y, true));
        }
        if let Some(mpn) = &part.mpn {
            out.push_str(&property("MPN", mpn, &x, &y, true));
        }
        if !part.pin_map.is_empty() {
            let mapping = part
                .pin_map
                .iter()
                .map(|(logical, physical)| format!("{logical}:{physical}"))
                .collect::<Vec<_>>()
                .join(";");
            out.push_str(&property("Kessetsu_Pin_Map", &mapping, &x, &y, true));
        }
        if let Some(note) = &part.note {
            out.push_str(&property("Kessetsu_Part_Note", note, &x, &y, true));
        }
        if !part.ratings.is_empty() {
            let rating_name = |kind| match kind {
                PartRatingKind::PeakVoltage => "peak_voltage",
                PartRatingKind::PeakCurrent => "peak_current",
                PartRatingKind::AverageDissipation => "average_dissipation",
            };
            let ratings = part
                .ratings
                .iter()
                .map(|rating| {
                    format!(
                        "{}<={}",
                        rating_name(rating.kind),
                        crate::sim_result::format_quantity(rating.limit.value, rating.limit.unit)
                    )
                })
                .collect::<Vec<_>>()
                .join("; ");
            let conditions = part
                .ratings
                .iter()
                .map(|rating| format!("{}: {}", rating_name(rating.kind), rating.conditions))
                .collect::<Vec<_>>()
                .join("; ");
            let mut sources = part
                .ratings
                .iter()
                .filter_map(|rating| rating.source.clone())
                .collect::<Vec<_>>();
            sources.sort();
            sources.dedup();
            out.push_str(&property("Kessetsu_Ratings", &ratings, &x, &y, true));
            out.push_str(&property(
                "Kessetsu_Rating_Conditions",
                &conditions,
                &x,
                &y,
                true,
            ));
            if !sources.is_empty() {
                out.push_str(&property(
                    "Kessetsu_Rating_Sources",
                    &sources.join("; "),
                    &x,
                    &y,
                    true,
                ));
            }
        }
    }
    if let Some(model) = &component.model {
        out.push_str(&property("Kessetsu_Model", model, &x, &y, true));
    }
    if !component.instance_parameters.is_empty() {
        let parameters = component
            .instance_parameters
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        out.push_str(&property(
            "Kessetsu_Instance_Parameters",
            &parameters,
            &x,
            &y,
            true,
        ));
    }
    if let Some(metadata) = &component.model_metadata
        && metadata.resource.is_some()
    {
        out.push_str(&property(
            "Kessetsu_Model_Hash",
            &metadata.content_hash,
            &x,
            &y,
            true,
        ));
        out.push_str(&property(
            "Kessetsu_Model_Resource",
            metadata.resource.as_deref().unwrap_or(""),
            &x,
            &y,
            true,
        ));
        out.push_str(&property(
            "Kessetsu_Model_Entry",
            metadata.entry.as_deref().unwrap_or(""),
            &x,
            &y,
            true,
        ));
        out.push_str(&property(
            "Kessetsu_Model_Simulator",
            &metadata.simulator,
            &x,
            &y,
            true,
        ));
        out.push_str(&property(
            "Kessetsu_Model_Redistribution",
            metadata.redistribution.as_deref().unwrap_or(""),
            &x,
            &y,
            true,
        ));
    }
    for (index, pin) in component.pins.iter().enumerate() {
        out.push_str(&format!(
            "    (pin {} (uuid {}))\n",
            quoted(&physical_pin_number(part, &pin.name, index + 1)),
            quoted(&uuid(&format!("kicad:pin:{}:{index}", component.id)))
        ));
    }
    out.push_str(&format!(
        "    (instances (project {} (path {} (reference {}) (unit 1))))\n  )\n",
        quoted("Kessetsu"),
        quoted(&format!("/{root_uuid}")),
        quoted(&component.reference)
    ));
    out
}

/// Generates a self-contained KiCad 9/10 s-expression schematic exclusively
/// from verified Schematic IR. Per-instance embedded symbols keep the file
/// portable and put every KiCad pin exactly on its canonical graph anchor.
pub fn generate_kicad_sch(schematic: &Schematic) -> Result<String, ExportError> {
    generate_kicad_sch_with_parts(schematic, None)
}

pub fn generate_kicad_sch_with_parts(
    schematic: &Schematic,
    circuit: Option<&CircuitIR>,
) -> Result<String, ExportError> {
    if !schematic.connectivity.verified
        || !crate::schematic_geometry::geometry_errors(
            &schematic.components,
            &schematic.wires,
            &schematic.junctions,
            &schematic.labels,
            &schematic.crossings,
        )
        .is_empty()
    {
        return Err(ExportError {
            code: "KES-X003".to_string(),
            message: "canonical connectivity proof failed; KiCad export stopped".to_string(),
            diagnostics: Vec::new(),
        });
    }
    if schematic
        .components
        .iter()
        .any(|component| component.pins.is_empty())
    {
        return Err(ExportError {
            code: "KES-X012".to_string(),
            message: "KiCad exporter cannot represent a component without typed pins".to_string(),
            diagnostics: Vec::new(),
        });
    }

    let schematic_json = serde_json::to_vec(schematic).unwrap_or_default();
    let root_uuid = uuid(&format!("kicad:root:{:x}", Sha256::digest(&schematic_json)));
    let mut out = format!(
        "(kicad_sch\n  (version 20241209)\n  (generator {})\n  (generator_version {})\n  (uuid {})\n  (paper {})\n  (title_block (title {}) (comment 1 {}))\n  (lib_symbols\n",
        quoted("kessetsu"),
        quoted(env!("CARGO_PKG_VERSION")),
        quoted(&root_uuid),
        quoted(paper_size(schematic)),
        quoted("Kessetsu Schematic"),
        quoted(&format!(
            "{} / {}",
            crate::schematic::SCHEMATIC_SCHEMA_VERSION,
            crate::exporter::EXPORT_SCHEMA_VERSION
        ))
    );
    for component in &schematic.components {
        let part = circuit.and_then(|circuit| {
            circuit
                .physical_parts
                .assignments
                .iter()
                .find(|part| part.component == component.id)
        });
        out.push_str(&library_symbol(component, part));
    }
    out.push_str("  )\n");

    for junction in &schematic.junctions {
        let (x, y) = point(schematic, junction.point);
        out.push_str(&format!(
            "  (junction (at {x} {y}) (diameter 0) (color 0 0 0 0) (uuid {}))\n",
            quoted(&uuid(&format!("kicad:junction:{}", junction.id)))
        ));
    }
    for wire in &schematic.wires {
        for (segment, pair) in wire.points.windows(2).enumerate() {
            let (x1, y1) = point(schematic, pair[0]);
            let (x2, y2) = point(schematic, pair[1]);
            out.push_str(&format!(
                "  (wire (pts (xy {x1} {y1}) (xy {x2} {y2})) (stroke (width 0) (type default)) (uuid {}))\n",
                quoted(&uuid(&format!("kicad:wire:{}:{segment}", wire.id)))
            ));
        }
    }
    for label in &schematic.labels {
        let attached = schematic
            .components
            .iter()
            .find(|component| component.id == label.attached_to.component)
            .and_then(|component| {
                component
                    .pins
                    .iter()
                    .find(|pin| pin.name == label.attached_to.pin)
            })
            .ok_or_else(|| ExportError {
                code: "KES-X018".to_string(),
                message: format!(
                    "KiCad net label '{}' has no canonical attachment {}.{}",
                    label.text, label.attached_to.component, label.attached_to.pin
                ),
                diagnostics: Vec::new(),
            })?;

        // Orient each outward label stub along the canonical catalog pin side
        // so corner pins (e.g. BJT collector/emitter) extend cleanly away from
        // the symbol body instead of colliding sideways.
        let (label_point, justify) = match attached.side {
            PinSide::Left => (
                Point {
                    x: attached.point.x - 1,
                    y: attached.point.y,
                },
                "right bottom",
            ),
            PinSide::Right => (
                Point {
                    x: attached.point.x + 1,
                    y: attached.point.y,
                },
                "left bottom",
            ),
            PinSide::Top => (
                Point {
                    x: attached.point.x,
                    y: attached.point.y - 1,
                },
                "bottom",
            ),
            PinSide::Bottom => (
                Point {
                    x: attached.point.x,
                    y: attached.point.y + 1,
                },
                "top",
            ),
        };
        let (pin_x, pin_y) = point(schematic, attached.point);
        let (x, y) = point(schematic, label_point);
        out.push_str(&format!(
            "  (wire (pts (xy {pin_x} {pin_y}) (xy {x} {y})) (stroke (width 0) (type default)) (uuid {}))\n",
            quoted(&uuid(&format!("kicad:label-stub:{}", label.id)))
        ));
        out.push_str(&format!(
            "  (label {} (at {x} {y} 0) (effects (font (size 1.27 1.27)) (justify {justify})) (uuid {}))\n",
            quoted(&label.text),
            quoted(&uuid(&format!("kicad:label:{}", label.id)))
        ));
    }
    for component in &schematic.components {
        let part = circuit.and_then(|circuit| {
            circuit
                .physical_parts
                .assignments
                .iter()
                .find(|part| part.component == component.id)
        });
        out.push_str(&instance(schematic, component, &root_uuid, part));
    }
    out.push_str("  (sheet_instances (path \"/\" (page \"1\")))\n)\n");
    Ok(out)
}
