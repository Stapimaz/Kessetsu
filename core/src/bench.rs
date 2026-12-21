//! Human-owned test benches for externally authored designs.
//!
//! A bench is an ordinary `.kess` circuit written by the person who owns the
//! requirements: supplies, stimulus, load, analyses and assertions. It
//! instantiates the design under test (DUT) through a module that the design
//! file provides. Composition takes only module and model declarations from
//! the design, so whoever writes the design cannot change the test setup.
//!
//! Bench-only line form, at the top level of the bench:
//!
//! ```text
//! dut <Module> [allow kind, ...] [forbid kind, ...]
//! ```
//!
//! `only kind, ...` switches to an allowlist of component kinds. Inside every
//! instance of a DUT module the defaults forbid independent and ideal
//! controlled sources, models declared by the design itself
//! (`custom_model`), initial conditions on DUT-internal nets (`initial`) and
//! non-positive resistor/capacitor/inductor values (`nonphysical_value`).
//! Built-in models, exact-version packages and models declared by the bench
//! remain usable, so a bench can supply vetted part models.

use crate::ast::Statement;
use crate::compiler::{Diagnostic, DiagnosticSeverity, DiagnosticStage};
use crate::component::source_keyword;
use crate::ir::{CircuitIR, ComponentKind, ComponentParams, ModelSource};
use crate::parser::{KessetsuParser, Rule, parse_program};
use pest::Parser;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub const BENCH_SCHEMA_VERSION: &str = "kessetsu.bench.v1";

/// Component keywords plus `custom_model` (any non-built-in model).
pub const POLICY_KINDS: &[&str] = &[
    "resistor",
    "capacitor",
    "inductor",
    "diode",
    "transistor",
    "mosfet",
    "jfet",
    "switch",
    "opamp",
    "device",
    "source",
    "current_source",
    "vcvs",
    "vccs",
    "ccvs",
    "cccs",
    "custom_model",
    "initial",
    "nonphysical_value",
];

/// Policy kinds that are not component keywords.
const NON_COMPONENT_KINDS: &[&str] = &["custom_model", "initial", "nonphysical_value"];

/// Elements that could replace the design's real behavior.
pub const DEFAULT_FORBIDDEN: &[&str] = &[
    "source",
    "current_source",
    "vcvs",
    "vccs",
    "ccvs",
    "cccs",
    "custom_model",
    "initial",
    "nonphysical_value",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DutPolicy {
    pub module: String,
    pub forbidden: Vec<String>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Segment {
    composed_start: usize,
    design_start: usize,
    lines: usize,
}

/// A bench and a design combined into one compilable source.
#[derive(Debug, Clone)]
pub struct BenchComposition {
    pub source: String,
    pub bench_sha256: String,
    pub design_sha256: String,
    pub policies: Vec<DutPolicy>,
    /// Lowercase names of models, subcircuits and external subcircuits that
    /// the design itself declares (the `custom_model` policy kind).
    pub design_models: BTreeSet<String>,
    /// Informational notes, such as ignored design top-level statements.
    pub notes: Vec<Diagnostic>,
    bench_lines: usize,
    segments: Vec<Segment>,
}

fn sha256(text: &str) -> String {
    format!("sha256:{:x}", Sha256::digest(text.as_bytes()))
}

fn bench_error(code: &str, message: impl Into<String>, line: Option<usize>) -> Diagnostic {
    Diagnostic {
        code: code.to_string(),
        severity: DiagnosticSeverity::Error,
        stage: DiagnosticStage::Requirements,
        message: message.into(),
        component: None,
        pin: None,
        field: None,
        line,
        column: line.map(|_| 1),
    }
}

fn parse_failure(origin: &str, error: pest::error::Error<Rule>) -> Diagnostic {
    let (line, column) = match error.line_col {
        pest::error::LineColLocation::Pos((line, column))
        | pest::error::LineColLocation::Span((line, column), _) => (line, column),
    };
    let mut diagnostic = bench_error(
        "KES-B001",
        format!("[{origin}] {}", error.variant.message()),
        Some(line),
    );
    diagnostic.column = Some(column);
    diagnostic
}

fn strip_comment(line: &str) -> &str {
    line.split_once("//").map_or(line, |(code, _)| code)
}

/// Parses one `dut` line. `tokens[0]` is the keyword.
fn parse_dut_line(line_number: usize, code: &str) -> Result<DutPolicy, Box<Diagnostic>> {
    let tokens: Vec<&str> = code
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|token| !token.is_empty())
        .collect();
    let Some(module) = tokens.get(1) else {
        return Err(Box::new(bench_error(
            "KES-B001",
            "[bench] `dut` needs a module name, for example `dut Amplifier`",
            Some(line_number),
        )));
    };
    if !module
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
        || module.starts_with(|c: char| c.is_ascii_digit())
    {
        return Err(Box::new(bench_error(
            "KES-B001",
            format!("[bench] `{module}` is not a valid module name"),
            Some(line_number),
        )));
    }
    let mut forbidden: BTreeSet<String> = DEFAULT_FORBIDDEN
        .iter()
        .map(|kind| kind.to_string())
        .collect();
    // Some(true) = forbid, Some(false) = allow.
    let mut mode: Option<bool> = None;
    let mut only_used = false;
    for token in &tokens[2..] {
        match *token {
            "allow" => mode = Some(false),
            "forbid" => mode = Some(true),
            "only" => {
                if only_used {
                    return Err(Box::new(bench_error(
                        "KES-B001",
                        "[bench] `only` may appear once per dut line",
                        Some(line_number),
                    )));
                }
                only_used = true;
                // Allowlist: forbid every component kind, then allow the
                // listed ones. Non-component defaults keep their state.
                for kind in POLICY_KINDS {
                    if !NON_COMPONENT_KINDS.contains(kind) {
                        forbidden.insert(kind.to_string());
                    }
                }
                mode = Some(false);
            }
            kind => {
                if !POLICY_KINDS.contains(&kind) {
                    return Err(Box::new(bench_error(
                        "KES-B001",
                        format!(
                            "[bench] unknown DUT policy kind `{kind}`; expected one of: {}",
                            POLICY_KINDS.join(", ")
                        ),
                        Some(line_number),
                    )));
                }
                match mode {
                    Some(true) => {
                        forbidden.insert(kind.to_string());
                    }
                    Some(false) => {
                        forbidden.remove(kind);
                    }
                    None => {
                        return Err(Box::new(bench_error(
                            "KES-B001",
                            format!(
                                "[bench] write `allow {kind}`, `forbid {kind}` or `only {kind}` after the module name"
                            ),
                            Some(line_number),
                        )));
                    }
                }
            }
        }
    }
    Ok(DutPolicy {
        module: module.to_string(),
        forbidden: forbidden.into_iter().collect(),
        line: line_number,
    })
}

/// Extracts top-level `dut` lines, replacing each with a blank line so the
/// remaining bench keeps its original line numbers.
fn extract_policies(bench: &str) -> Result<(String, Vec<DutPolicy>), Vec<Diagnostic>> {
    let mut stripped = String::with_capacity(bench.len() + 1);
    let mut policies = Vec::new();
    let mut errors = Vec::new();
    let mut depth: i64 = 0;
    for (index, line) in bench.lines().enumerate() {
        let code = strip_comment(line).trim();
        let is_dut = code == "dut" || code.starts_with("dut ") || code.starts_with("dut\t");
        if is_dut {
            if depth > 0 {
                errors.push(bench_error(
                    "KES-B001",
                    "[bench] `dut` must be written at the top level of the bench, not inside a module",
                    Some(index + 1),
                ));
            } else {
                match parse_dut_line(index + 1, code) {
                    Ok(policy) => policies.push(policy),
                    Err(error) => errors.push(*error),
                }
            }
            stripped.push('\n');
            continue;
        }
        depth += code.matches('{').count() as i64 - code.matches('}').count() as i64;
        stripped.push_str(line);
        stripped.push('\n');
    }
    let mut seen = BTreeSet::new();
    for policy in &policies {
        if !seen.insert(policy.module.clone()) {
            errors.push(bench_error(
                "KES-B001",
                format!(
                    "[bench] module `{}` has more than one `dut` line",
                    policy.module
                ),
                Some(policy.line),
            ));
        }
    }
    if policies.is_empty() && errors.is_empty() {
        errors.push(bench_error(
            "KES-B001",
            "[bench] a bench must name its design under test with a top-level `dut <Module>` line",
            None,
        ));
    }
    if errors.is_empty() {
        Ok((stripped, policies))
    } else {
        Err(errors)
    }
}

/// Combines a human-owned bench with the module and model declarations of a
/// design. The design's top-level statements are ignored.
pub fn compose_bench(bench: &str, design: &str) -> Result<BenchComposition, Vec<Diagnostic>> {
    // Identities hash the exact bytes supplied; parsing ignores a UTF-8 BOM.
    let (bench_sha256, design_sha256) = (sha256(bench), sha256(design));
    let bench = crate::parser::strip_bom(bench);
    let design = crate::parser::strip_bom(design);
    let (bench_source, policies) = extract_policies(bench)?;
    let bench_program =
        parse_program(&bench_source).map_err(|error| vec![parse_failure("bench", error)])?;
    let design_program =
        parse_program(design).map_err(|error| vec![parse_failure("design", error)])?;

    let bench_modules: BTreeSet<&str> = bench_program
        .modules
        .iter()
        .map(|module| module.name.as_str())
        .collect();
    let design_modules: BTreeSet<&str> = design_program
        .modules
        .iter()
        .map(|module| module.name.as_str())
        .collect();

    let mut errors = Vec::new();
    for name in bench_modules.intersection(&design_modules) {
        errors.push(bench_error(
            "KES-B001",
            format!("[bench] module `{name}` is defined by both the bench and the design"),
            None,
        ));
    }
    for policy in &policies {
        if bench_modules.contains(policy.module.as_str()) {
            errors.push(bench_error(
                "KES-B001",
                format!(
                    "[bench] DUT module `{}` is defined by the bench; the design must provide it",
                    policy.module
                ),
                Some(policy.line),
            ));
        } else if !design_modules.contains(policy.module.as_str()) {
            let available = if design_modules.is_empty() {
                "the design defines no modules".to_string()
            } else {
                format!(
                    "the design defines: {}",
                    design_modules
                        .iter()
                        .copied()
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            errors.push(bench_error(
                "KES-B001",
                format!(
                    "[bench] DUT module `{}` is not defined by the design ({available})",
                    policy.module
                ),
                Some(policy.line),
            ));
        }
    }
    // Port contract: every DUT port the bench connects must exist in the design.
    for policy in &policies {
        let Some(module) = design_program
            .modules
            .iter()
            .find(|module| module.name == policy.module)
        else {
            continue;
        };
        let instances: BTreeSet<&str> = bench_program
            .statements
            .iter()
            .filter_map(|statement| match statement {
                Statement::Use(usage) if usage.module_name == policy.module => {
                    Some(usage.inst_name.as_str())
                }
                _ => None,
            })
            .collect();
        let mut missing = BTreeSet::new();
        for statement in &bench_program.statements {
            if let Statement::Connect(connection) = statement {
                for pin in &connection.pins {
                    if instances.contains(pin.component.as_str()) && !module.pins.contains(&pin.pin)
                    {
                        missing.insert(pin.pin.clone());
                    }
                }
            }
        }
        if !missing.is_empty() {
            errors.push(bench_error(
                "KES-B001",
                format!(
                    "[design] module `{}({})` lacks port(s) the bench connects: {}",
                    policy.module,
                    module.pins.join(", "),
                    missing.into_iter().collect::<Vec<_>>().join(", ")
                ),
                None,
            ));
        }
    }
    let pairs = KessetsuParser::parse(Rule::program, design)
        .map_err(|error| vec![parse_failure("design", error)])?;
    let mut design_items = Vec::new();
    for program in pairs {
        for item in program.into_inner() {
            if item.as_rule() != Rule::top_level {
                continue;
            }
            let Some(inner) = item.into_inner().next() else {
                continue;
            };
            if inner.as_rule() == Rule::module_decl {
                let mut module_name = String::new();
                for child in inner.clone().into_inner() {
                    match child.as_rule() {
                        Rule::ident if module_name.is_empty() => {
                            module_name = child.as_str().to_string();
                        }
                        Rule::statement => {
                            if let Some(stmt) = child.into_inner().next() {
                                let forbidden_kind = match stmt.as_rule() {
                                    Rule::sim_cmd => Some("simulate"),
                                    Rule::assert_stmt => Some("assert"),
                                    _ => None,
                                };
                                if let Some(kind) = forbidden_kind {
                                    let (line, column) = stmt.as_span().start_pos().line_col();
                                    let mut diagnostic = bench_error(
                                        "KES-B002",
                                        format!(
                                            "[design] DUT policy: `{kind}` statements are forbidden inside module `{module_name}`; the bench owns all analyses and assertions"
                                        ),
                                        Some(line),
                                    );
                                    diagnostic.column = Some(column);
                                    errors.push(diagnostic);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            design_items.push(inner);
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let design_models: BTreeSet<String> = design_program
        .models
        .iter()
        .map(|model| model.name.to_ascii_lowercase())
        .chain(
            design_program
                .subcircuits
                .iter()
                .map(|model| model.name.to_ascii_lowercase()),
        )
        .chain(
            design_program
                .external_subcircuits
                .iter()
                .map(|model| model.name.to_ascii_lowercase()),
        )
        .collect();

    let mut source = bench_source;
    let mut composed_line = source.lines().count();
    let bench_lines = composed_line;
    source.push_str("// ---- design declarations (composed by kess bench) ----\n");
    composed_line += 1;

    let mut segments = Vec::new();
    let mut ignored = 0usize;
    for inner in design_items {
        match inner.as_rule() {
            Rule::module_decl
            | Rule::model_decl
            | Rule::subcircuit_decl
            | Rule::external_subcircuit_decl
            | Rule::model_include => {
                let text = inner.as_str().trim_end();
                let lines = text.lines().count().max(1);
                let design_start = inner.as_span().start_pos().line_col().0;
                segments.push(Segment {
                    composed_start: composed_line + 1,
                    design_start,
                    lines,
                });
                source.push_str(text);
                source.push('\n');
                composed_line += lines;
            }
            _ => ignored += 1,
        }
    }

    let mut notes = Vec::new();
    if ignored > 0 {
        notes.push(Diagnostic {
            code: "KES-B004".to_string(),
            severity: DiagnosticSeverity::Info,
            stage: DiagnosticStage::Requirements,
            message: format!(
                "[design] {ignored} top-level statement(s) ignored in bench mode; the bench owns sources, loads, analyses and assertions"
            ),
            component: None,
            pin: None,
            field: None,
            line: None,
            column: None,
        });
    }

    Ok(BenchComposition {
        source,
        bench_sha256,
        design_sha256,
        policies,
        design_models,
        notes,
        bench_lines,
        segments,
    })
}

impl BenchComposition {
    /// Rewrites composed-source line numbers to the originating file and
    /// prefixes each located message with `[bench]` or `[design]`.
    pub fn remap(&self, diagnostics: &mut [Diagnostic]) {
        for diagnostic in diagnostics {
            let Some(line) = diagnostic.line else {
                continue;
            };
            if diagnostic.message.starts_with("[bench]")
                || diagnostic.message.starts_with("[design]")
            {
                continue;
            }
            if line <= self.bench_lines {
                diagnostic.message = format!("[bench] {}", diagnostic.message);
            } else if let Some(segment) = self.segments.iter().find(|segment| {
                line >= segment.composed_start && line < segment.composed_start + segment.lines
            }) {
                diagnostic.line = Some(segment.design_start + (line - segment.composed_start));
                diagnostic.message = format!("[design] {}", diagnostic.message);
            }
        }
    }

    /// Checks every DUT policy against the compiled circuit.
    pub fn check_policies(&self, circuit: &CircuitIR) -> Vec<Diagnostic> {
        check_dut_policies(&self.policies, &self.design_models, circuit)
    }
}

/// Enforces DUT policies using each component's module instance path and
/// model provenance.
pub fn check_dut_policies(
    policies: &[DutPolicy],
    design_models: &BTreeSet<String>,
    circuit: &CircuitIR,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for policy in policies {
        let instances: Vec<(String, Vec<String>)> = circuit
            .components
            .iter()
            .filter_map(|comp| match &comp.parameters {
                ComponentParams::ModulePort {
                    module_name,
                    instance_path,
                    ..
                } if module_name == &policy.module => {
                    Some((comp.id.clone(), instance_path.clone()))
                }
                _ => None,
            })
            .collect();
        if instances.is_empty() {
            diagnostics.push(bench_error(
                "KES-B001",
                format!(
                    "[bench] DUT module `{}` is never instantiated; add `use {} DUT` and connect its ports",
                    policy.module, policy.module
                ),
                Some(policy.line),
            ));
            continue;
        }
        for comp in &circuit.components {
            if comp.kind == ComponentKind::ModulePort {
                continue;
            }
            let Some((instance, _)) = instances
                .iter()
                .find(|(_, path)| !path.is_empty() && comp.instance_path.starts_with(path))
            else {
                continue;
            };
            let keyword = source_keyword(&comp.kind);
            let article = if keyword.starts_with(['a', 'e', 'i', 'o', 'u']) {
                "an"
            } else {
                "a"
            };
            if policy.forbidden.iter().any(|kind| kind == keyword) {
                let mut diagnostic = bench_error(
                    "KES-B002",
                    format!(
                        "DUT policy: {} is {article} `{keyword}` inside DUT instance {instance}; the bench forbids `{keyword}` inside `{}`. The design must produce this behavior from real components (the bench author can add `allow {keyword}` to the dut line).",
                        comp.id, policy.module
                    ),
                    Some(policy.line),
                );
                diagnostic.component = Some(comp.id.clone());
                diagnostics.push(diagnostic);
            }
            if policy.forbidden.iter().any(|kind| kind == "custom_model")
                && let Some(model) = &comp.model
                && matches!(
                    model.source,
                    ModelSource::UserDefined | ModelSource::External
                )
                && design_models.contains(&model.name.to_ascii_lowercase())
            {
                let mut diagnostic = bench_error(
                    "KES-B002",
                    format!(
                        "DUT policy: {} uses model `{}` declared by the design inside DUT instance {instance}; the bench forbids `custom_model` inside `{}`. Use a built-in model or one the bench provides (the bench author can add `allow custom_model`).",
                        comp.id, model.name, policy.module
                    ),
                    Some(policy.line),
                );
                diagnostic.component = Some(comp.id.clone());
                diagnostics.push(diagnostic);
            }
            if policy
                .forbidden
                .iter()
                .any(|kind| kind == "nonphysical_value")
                && matches!(
                    comp.kind,
                    ComponentKind::Resistor | ComponentKind::Capacitor | ComponentKind::Inductor
                )
                && let ComponentParams::TwoPinPassive { value } = &comp.parameters
                && value.value <= 0.0
            {
                let mut diagnostic = bench_error(
                    "KES-B002",
                    format!(
                        "DUT policy: {} has a non-positive value ({}) inside DUT instance {instance}; physical {keyword}s are positive.",
                        comp.id, value.value
                    ),
                    Some(policy.line),
                );
                diagnostic.component = Some(comp.id.clone());
                diagnostics.push(diagnostic);
            }
        }
        if policy.forbidden.iter().any(|kind| kind == "initial") {
            for (instance, path) in &instances {
                if path.is_empty() {
                    continue;
                }
                let prefix = format!("{}_", path.join("_")).to_ascii_lowercase();
                for condition in &circuit.initial_conditions {
                    if condition.net.to_ascii_lowercase().starts_with(&prefix) {
                        diagnostics.push(bench_error(
                            "KES-B002",
                            format!(
                                "DUT policy: initial condition on {} inside DUT instance {instance}; the bench forbids `initial` inside `{}` because a precharged node can act as a hidden source.",
                                condition.net, policy.module
                            ),
                            Some(policy.line),
                        ));
                    }
                }
            }
        }
    }
    for diagnostic in &mut diagnostics {
        if !diagnostic.message.starts_with('[') {
            diagnostic.message = format!("[bench] {}", diagnostic.message);
        }
    }
    diagnostics
}
