// SPDX-License-Identifier: Apache-2.0
//
// Kessetsu-authored built-in device models and subcircuit macromodels emitted
// into generated SPICE netlists are provided under the Apache-2.0 license so
// that user-generated netlists remain unencumbered. Built-in part-numbered
// models are clean-room Kessetsu approximations anchored to public datasheet
// limits, not manufacturer-supplied SPICE models.

use crate::ast::{ExternalSubcircuitDecl, ModelDecl, ModelDeclKind, Program, SubcircuitDecl};
use crate::component::component_definition;
use crate::graph::format_spice_number;
use crate::ir::{
    BJTPolarity, ComponentKind, ExternalModelMetadata, ExternalParameterDefinition, FETPolarity,
    IRComponent, JFETPolarity, ModelDefinition, ModelManifest, ModelManifestEntry, ModelProvenance,
    ModelRef, ModelSource, RedistributionPolicy, ResolvedModelPackage, SemanticDiagnostic,
    SimulatorCompatibility, parse_si_value,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const MODEL_MANIFEST_SCHEMA_VERSION: &str = "kessetsu.models.v3";
pub const MODEL_LOCK_SCHEMA_VERSION: &str = "kessetsu.lock.v3";
const SIMULATOR_CAPABILITY: &str = "ngspice-35+";
pub const MAX_EXTERNAL_MODEL_BYTES: usize = 16 * 1024 * 1024;
pub type ExternalModelResources = BTreeMap<String, Vec<u8>>;

#[derive(Debug, Clone)]
pub struct ModelLibrary {
    models: BTreeMap<String, ModelRef>,
    packages: Vec<ResolvedModelPackage>,
}

impl ModelLibrary {
    pub fn resolve(&self, name: &str) -> Option<ModelRef> {
        self.models.get(&name.to_ascii_uppercase()).cloned()
    }

    pub fn manifest(&self, components: &[IRComponent]) -> ModelManifest {
        let names = components
            .iter()
            .filter_map(|component| component.model.as_ref())
            .map(|model| model.name.to_ascii_uppercase())
            .collect::<BTreeSet<_>>();
        let models = names
            .iter()
            .filter_map(|name| self.models.get(name))
            .map(|model| ModelManifestEntry {
                name: model.name.clone(),
                kind: model.kind.clone(),
                source: model.source.clone(),
                provenance: model.provenance.clone(),
                external: match &model.definition {
                    ModelDefinition::ExternalSubcircuit { metadata } => Some(metadata.clone()),
                    _ => None,
                },
            })
            .collect();
        ModelManifest {
            schema_version: MODEL_MANIFEST_SCHEMA_VERSION.to_string(),
            packages: self.packages.clone(),
            models,
        }
    }
}

pub fn resolve_program_models(program: &Program) -> Result<ModelLibrary, SemanticDiagnostic> {
    resolve_program_models_with_resources(program, &ExternalModelResources::new())
}

pub fn resolve_program_models_with_resources(
    program: &Program,
    resources: &ExternalModelResources,
) -> Result<ModelLibrary, SemanticDiagnostic> {
    let mut library = ModelLibrary {
        models: builtin_models()
            .into_iter()
            .map(|model| (model.name.to_ascii_uppercase(), model))
            .collect(),
        packages: Vec::new(),
    };

    let mut included_packages = BTreeSet::new();
    for include in &program.model_includes {
        let package_key = include.package.to_ascii_lowercase();
        if !included_packages.insert(package_key.clone()) {
            return Err(error(
                "KES-C013",
                format!("duplicate model package include '{}'", include.package),
                None,
                "model_include",
            ));
        }
        let (package, models) = resolve_package(&package_key, &include.version)?;
        for model in models {
            insert_model(&mut library.models, model)?;
        }
        library.packages.push(package);
    }

    for declaration in &program.models {
        let model = compile_user_model(declaration)?;
        insert_model(&mut library.models, model)?;
    }
    for declaration in &program.subcircuits {
        let model = compile_user_subcircuit(declaration)?;
        insert_model(&mut library.models, model)?;
    }
    for declaration in &program.external_subcircuits {
        let model = compile_external_subcircuit(declaration, resources)?;
        insert_model(&mut library.models, model)?;
    }
    library
        .packages
        .sort_by(|left, right| left.name.cmp(&right.name));
    Ok(library)
}

/// Every built-in model, in registry order (for discovery and documentation).
pub fn builtin_model_catalog() -> Vec<ModelRef> {
    builtin_models()
}

pub fn builtin_model(name: &str) -> Option<ModelRef> {
    builtin_models()
        .into_iter()
        .find(|model| model.name.eq_ignore_ascii_case(name))
}

pub fn validate_component_model_pins(
    kind: &ComponentKind,
    model: &ModelRef,
) -> Result<(), SemanticDiagnostic> {
    let pins = match &model.definition {
        ModelDefinition::Subcircuit { pins, .. } => pins,
        ModelDefinition::ExternalSubcircuit { metadata } => &metadata.pins,
        ModelDefinition::Device { .. } => return Ok(()),
    };
    let expected = component_definition(kind)
        .pins
        .iter()
        .map(|pin| pin.name.to_string())
        .collect::<Vec<_>>();
    if pins != &expected {
        return Err(error(
            "KES-C012",
            format!(
                "subcircuit '{}' pin order {:?} does not match {:?} catalog order {:?}",
                model.name, pins, kind, expected
            ),
            Some(&model.name),
            "pins",
        ));
    }
    Ok(())
}

pub fn validate_external_resource_reference(reference: &str) -> Result<(), String> {
    if reference.is_empty()
        || reference.len() > 512
        || reference.starts_with('/')
        || reference.contains(['\\', ':', '"', '\'', '\0', '\r', '\n'])
        || !reference.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '/' | '.' | '_' | '-' | ' ')
        })
        || reference.split('/').any(|segment| {
            segment.is_empty() || segment.trim() != segment || matches!(segment, "." | "..")
        })
    {
        return Err(
            "file must be a source-relative forward-slash path without traversal or control characters"
                .to_string(),
        );
    }
    Ok(())
}

pub fn lockfile_json(manifest: &ModelManifest) -> String {
    #[derive(serde::Serialize)]
    struct Lock<'a> {
        schema_version: &'static str,
        manifest_schema_version: &'a str,
        packages: &'a [ResolvedModelPackage],
        models: &'a [ModelManifestEntry],
    }
    serde_json::to_string_pretty(&Lock {
        schema_version: MODEL_LOCK_SCHEMA_VERSION,
        manifest_schema_version: &manifest.schema_version,
        packages: &manifest.packages,
        models: &manifest.models,
    })
    .expect("typed model lock must serialize")
        + "\n"
}

fn insert_model(
    models: &mut BTreeMap<String, ModelRef>,
    model: ModelRef,
) -> Result<(), SemanticDiagnostic> {
    let key = model.name.to_ascii_uppercase();
    if models.contains_key(&key) {
        return Err(error(
            "KES-C013",
            format!("model/subcircuit name '{}' is already defined", model.name),
            Some(&model.name),
            "name",
        ));
    }
    models.insert(key, model);
    Ok(())
}

fn resolve_package(
    name: &str,
    version: &str,
) -> Result<(ResolvedModelPackage, Vec<ModelRef>), SemanticDiagnostic> {
    if name != "kessetsu_analog" || version != "1.0.0" {
        return Err(error(
            "KES-C011",
            format!(
                "unavailable model package '{name}@{version}'; supported package is kessetsu_analog@1.0.0"
            ),
            None,
            "model_include",
        ));
    }
    let model = subcircuit_model(
        "KESSETSU_PACKAGE_OPAMP",
        ModelSource::Package,
        "Kessetsu kessetsu_analog package",
        "Apache-2.0",
        "1.0.0",
        500_000.0,
        2_000_000.0,
    );
    let package_content = definition_text(&model.definition);
    Ok((
        ResolvedModelPackage {
            name: "kessetsu_analog".to_string(),
            version: "1.0.0".to_string(),
            license: "Apache-2.0".to_string(),
            content_hash: content_hash(package_content),
        },
        vec![model],
    ))
}

/// Standard Ngspice junction-diode model parameters accepted by typed user models.
pub const DIODE_MODEL_PARAMETERS: &[&str] = &[
    "is", "rs", "n", "cjo", "cj0", "m", "vj", "tt", "bv", "ibv", "eg", "xti", "fc", "kf", "af",
    "isr", "nr", "ikf", "nbv", "ibvl", "nbvl", "tnom",
];

/// Standard Ngspice Gummel-Poon BJT model parameters accepted by typed user models.
pub const BJT_MODEL_PARAMETERS: &[&str] = &[
    "is", "bf", "nf", "vaf", "ikf", "ise", "ne", "br", "nr", "var", "ikr", "isc", "nc", "rb",
    "irb", "rbm", "re", "rc", "cje", "vje", "mje", "tf", "xtf", "vtf", "itf", "ptf", "cjc", "vjc",
    "mjc", "xcjc", "tr", "cjs", "vjs", "mjs", "xtb", "eg", "xti", "kf", "af", "fc", "tnom",
];

/// Ngspice level-1 MOSFET parameters accepted by typed user models. `cgd`/`cgs` are retained
/// for compatibility with earlier Kessetsu sources.
pub const MOSFET_MODEL_PARAMETERS: &[&str] = &[
    "vto", "kp", "gamma", "phi", "lambda", "rd", "rs", "cbd", "cbs", "is", "pb", "cgso", "cgdo",
    "cgbo", "rsh", "cj", "mj", "cjsw", "mjsw", "js", "tox", "ld", "u0", "fc", "nsub", "tnom", "kf",
    "af", "cgd", "cgs",
];

/// SPICE voltage-controlled switch parameters accepted by typed user models.
pub const SWITCH_MODEL_PARAMETERS: &[&str] = &["vt", "vh", "ron", "roff"];

/// Standard Ngspice JFET model parameters accepted by typed user models.
pub const JFET_MODEL_PARAMETERS: &[&str] = &[
    "vto", "beta", "lambda", "rd", "rs", "cgs", "cgd", "pb", "is", "fc", "b", "kf", "af", "tnom",
];

fn compile_user_model(declaration: &ModelDecl) -> Result<ModelRef, SemanticDiagnostic> {
    let (metadata, parameters) = split_metadata(&declaration.parameters, &declaration.name)?;
    let (kind, spice_kind, allowed): (ComponentKind, &str, &[&str]) = match declaration.kind {
        ModelDeclKind::Diode => {
            if declaration.polarity.is_some() {
                return Err(error(
                    "KES-C010",
                    "diode models do not accept polarity",
                    Some(&declaration.name),
                    "polarity",
                ));
            }
            (ComponentKind::Diode, "D", DIODE_MODEL_PARAMETERS)
        }
        ModelDeclKind::BJT => {
            let polarity = declaration.polarity.as_deref().ok_or_else(|| {
                error(
                    "KES-C010",
                    "BJT model requires npn or pnp polarity",
                    Some(&declaration.name),
                    "polarity",
                )
            })?;
            if polarity.eq_ignore_ascii_case("npn") {
                (
                    ComponentKind::BJT(BJTPolarity::NPN),
                    "NPN",
                    BJT_MODEL_PARAMETERS,
                )
            } else if polarity.eq_ignore_ascii_case("pnp") {
                (
                    ComponentKind::BJT(BJTPolarity::PNP),
                    "PNP",
                    BJT_MODEL_PARAMETERS,
                )
            } else {
                return Err(error(
                    "KES-C010",
                    format!("invalid BJT polarity '{polarity}'"),
                    Some(&declaration.name),
                    "polarity",
                ));
            }
        }
        ModelDeclKind::MOSFET => {
            let polarity = declaration.polarity.as_deref().ok_or_else(|| {
                error(
                    "KES-C010",
                    "MOSFET model requires nmos or pmos polarity",
                    Some(&declaration.name),
                    "polarity",
                )
            })?;
            if polarity.eq_ignore_ascii_case("nmos") {
                (
                    ComponentKind::MOSFET(FETPolarity::NMOS),
                    "NMOS",
                    MOSFET_MODEL_PARAMETERS,
                )
            } else if polarity.eq_ignore_ascii_case("pmos") {
                (
                    ComponentKind::MOSFET(FETPolarity::PMOS),
                    "PMOS",
                    MOSFET_MODEL_PARAMETERS,
                )
            } else {
                return Err(error(
                    "KES-C010",
                    format!("invalid MOSFET polarity '{polarity}'"),
                    Some(&declaration.name),
                    "polarity",
                ));
            }
        }
        ModelDeclKind::Switch => {
            if declaration.polarity.is_some() {
                return Err(error(
                    "KES-C010",
                    "switch models do not accept polarity",
                    Some(&declaration.name),
                    "polarity",
                ));
            }
            (ComponentKind::Switch, "SW", SWITCH_MODEL_PARAMETERS)
        }
        ModelDeclKind::Jfet => {
            let polarity = declaration.polarity.as_deref().ok_or_else(|| {
                error(
                    "KES-C004",
                    format!(
                        "JFET model '{}' must declare NJF or PJF variant",
                        declaration.name
                    ),
                    Some(&declaration.name),
                    "polarity",
                )
            })?;
            if polarity.eq_ignore_ascii_case("njf") || polarity.eq_ignore_ascii_case("n") {
                (
                    ComponentKind::JFET(JFETPolarity::NJF),
                    "NJF",
                    JFET_MODEL_PARAMETERS,
                )
            } else if polarity.eq_ignore_ascii_case("pjf") || polarity.eq_ignore_ascii_case("p") {
                (
                    ComponentKind::JFET(JFETPolarity::PJF),
                    "PJF",
                    JFET_MODEL_PARAMETERS,
                )
            } else {
                return Err(error(
                    "KES-C004",
                    format!(
                        "JFET model '{}' must declare NJF or PJF variant",
                        declaration.name
                    ),
                    Some(&declaration.name),
                    "polarity",
                ));
            }
        }
    };
    let parameters = canonical_parameters(&parameters, allowed, &declaration.name)?;
    if parameters.is_empty() {
        return Err(error(
            "KES-C010",
            "user model requires at least one typed electrical parameter",
            Some(&declaration.name),
            "parameters",
        ));
    }
    if kind == ComponentKind::Switch {
        for (param_name, param_val) in &parameters {
            if (param_name == "ron" || param_name == "roff") && *param_val <= 0.0 {
                return Err(error(
                    "KES-C010",
                    "switch model ron and roff must be positive",
                    Some(&declaration.name),
                    param_name,
                ));
            }
        }
    }
    let body = parameters
        .iter()
        .map(|(name, value)| format!("{name}={}", format_spice_number(*value)))
        .collect::<Vec<_>>()
        .join(" ");
    let directive = format!(".model {} {spice_kind} ({body})", declaration.name);
    Ok(model_ref(
        &declaration.name,
        kind,
        ModelSource::UserDefined,
        ModelDefinition::Device { directive },
        metadata.source,
        metadata.license,
        metadata.version,
    ))
}

fn compile_user_subcircuit(declaration: &SubcircuitDecl) -> Result<ModelRef, SemanticDiagnostic> {
    if !declaration.kind.eq_ignore_ascii_case("opamp") {
        return Err(error(
            "KES-C012",
            format!("unsupported subcircuit kind '{}'", declaration.kind),
            Some(&declaration.name),
            "kind",
        ));
    }
    let expected = component_definition(&ComponentKind::OpAmp)
        .pins
        .iter()
        .map(|pin| pin.name.to_string())
        .collect::<Vec<_>>();
    if declaration.pins != expected {
        return Err(error(
            "KES-C012",
            format!(
                "opamp subcircuit '{}' pins {:?} must exactly match catalog order {:?}",
                declaration.name, declaration.pins, expected
            ),
            Some(&declaration.name),
            "pins",
        ));
    }
    let (metadata, parameters) = split_metadata(&declaration.parameters, &declaration.name)?;
    let values = canonical_parameters(
        &parameters,
        &["gain", "bandwidth", "rail_headroom", "slew_rate", "rout"],
        &declaration.name,
    )?;
    let gain = *values.get("gain").ok_or_else(|| {
        error(
            "KES-C012",
            "opamp subcircuit requires gain",
            Some(&declaration.name),
            "gain",
        )
    })?;
    let bandwidth = *values.get("bandwidth").ok_or_else(|| {
        error(
            "KES-C012",
            "opamp subcircuit requires bandwidth",
            Some(&declaration.name),
            "bandwidth",
        )
    })?;
    if gain <= 0.0 || bandwidth <= 0.0 {
        return Err(error(
            "KES-C012",
            "opamp gain and bandwidth must be positive",
            Some(&declaration.name),
            "parameters",
        ));
    }
    let rail_headroom = match values.get("rail_headroom") {
        Some(&hr) => {
            if hr < 0.0 {
                return Err(error(
                    "KES-C012",
                    "opamp rail_headroom must be non-negative",
                    Some(&declaration.name),
                    "rail_headroom",
                ));
            }
            hr
        }
        None => 0.0,
    };
    let slew_rate = match values.get("slew_rate") {
        Some(&sr) => {
            if sr <= 0.0 {
                return Err(error(
                    "KES-C012",
                    "opamp slew_rate must be positive",
                    Some(&declaration.name),
                    "slew_rate",
                ));
            }
            Some(sr)
        }
        None => None,
    };
    let rout = match values.get("rout") {
        Some(&r) => {
            if r <= 0.0 {
                return Err(error(
                    "KES-C012",
                    "opamp rout must be positive",
                    Some(&declaration.name),
                    "rout",
                ));
            }
            Some(r)
        }
        None => None,
    };
    Ok(opamp_subcircuit_model_with_options(
        &declaration.name,
        ModelSource::UserDefined,
        metadata.source,
        metadata.license,
        metadata.version,
        gain,
        bandwidth,
        rail_headroom,
        rail_headroom,
        slew_rate,
        rout,
    ))
}

fn compile_external_subcircuit(
    declaration: &ExternalSubcircuitDecl,
    resources: &ExternalModelResources,
) -> Result<ModelRef, SemanticDiagnostic> {
    let kind = match declaration.kind.to_ascii_lowercase().as_str() {
        "opamp" => ComponentKind::OpAmp,
        "comparator" => ComponentKind::ExternalDevice(crate::ir::ExternalDeviceFamily::Comparator),
        "two_terminal" => {
            ComponentKind::ExternalDevice(crate::ir::ExternalDeviceFamily::TwoTerminal)
        }
        _ => {
            return Err(error(
                "KES-C014",
                format!(
                    "unsupported external subcircuit kind '{}'",
                    declaration.kind
                ),
                Some(&declaration.name),
                "kind",
            ));
        }
    };
    let expected_pins = component_definition(&kind)
        .pins
        .iter()
        .map(|pin| pin.name.to_string())
        .collect::<Vec<_>>();
    if declaration.pins != expected_pins {
        return Err(error(
            "KES-C012",
            format!(
                "external device '{}' pins {:?} must exactly match catalog order {:?}",
                declaration.name, declaration.pins, expected_pins
            ),
            Some(&declaration.name),
            "pins",
        ));
    }

    let allowed = [
        "file",
        "entry",
        "sha256",
        "version",
        "license",
        "source",
        "simulator",
        "redistribution",
        "instance_parameters",
    ];
    let mut values = BTreeMap::new();
    for value in &declaration.parameters {
        let key = value.name.to_ascii_lowercase();
        if !allowed.contains(&key.as_str()) {
            return Err(error(
                "KES-C014",
                format!(
                    "unsupported external subcircuit field '{}'; allowed fields: {}",
                    value.name,
                    allowed.join(", ")
                ),
                Some(&declaration.name),
                &value.name,
            ));
        }
        if values.insert(key, value.value.clone()).is_some() {
            return Err(error(
                "KES-C014",
                format!("duplicate external subcircuit field '{}'", value.name),
                Some(&declaration.name),
                &value.name,
            ));
        }
    }
    let mut required = |field: &str| {
        values.remove(field).ok_or_else(|| {
            error(
                "KES-C014",
                format!("external subcircuit requires {field} metadata"),
                Some(&declaration.name),
                field,
            )
        })
    };
    let resource = required("file")?;
    let entry = required("entry")?;
    let expected_hash = required("sha256")?.to_ascii_lowercase();
    let version = required("version")?;
    let license = required("license")?;
    let source = required("source")?;
    let simulator = match required("simulator")?.to_ascii_lowercase().as_str() {
        "ngspice" => SimulatorCompatibility::Ngspice,
        "ngspice_ps" => SimulatorCompatibility::NgspicePs,
        value => {
            return Err(error(
                "KES-C014",
                format!(
                    "unsupported external simulator mode '{value}'; expected ngspice or ngspice_ps"
                ),
                Some(&declaration.name),
                "simulator",
            ));
        }
    };
    let redistribution = match required("redistribution")?.to_ascii_lowercase().as_str() {
        "permitted" => RedistributionPolicy::Permitted,
        "prohibited" => RedistributionPolicy::Prohibited,
        value => {
            return Err(error(
                "KES-C014",
                format!(
                    "unsupported redistribution policy '{value}'; expected permitted or prohibited"
                ),
                Some(&declaration.name),
                "redistribution",
            ));
        }
    };
    let instance_parameters = parse_external_parameter_definitions(
        values.remove("instance_parameters").as_deref(),
        &declaration.name,
    )?;

    validate_external_resource_reference(&resource).map_err(|reason| {
        error(
            "KES-C014",
            format!("invalid external model file reference '{resource}': {reason}"),
            Some(&declaration.name),
            "file",
        )
    })?;
    if !is_safe_identifier(&entry) {
        return Err(error(
            "KES-C014",
            format!("invalid external subcircuit entry '{entry}'"),
            Some(&declaration.name),
            "entry",
        ));
    }
    if expected_hash.len() != 64 || !expected_hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(error(
            "KES-C014",
            "external subcircuit sha256 must contain exactly 64 hexadecimal characters",
            Some(&declaration.name),
            "sha256",
        ));
    }
    for (field, value) in [
        ("version", &version),
        ("license", &license),
        ("source", &source),
    ] {
        if value.is_empty()
            || value.len() > 1024
            || value
                .chars()
                .any(|character| character.is_control() || matches!(character, '"' | '\''))
        {
            return Err(error(
                "KES-C014",
                format!("unsafe or invalid external {field} metadata"),
                Some(&declaration.name),
                field,
            ));
        }
    }

    let bytes = resources.get(&resource).ok_or_else(|| {
        error(
            "KES-C015",
            format!("external model resource '{resource}' was not supplied"),
            Some(&declaration.name),
            "file",
        )
    })?;
    if bytes.len() > MAX_EXTERNAL_MODEL_BYTES {
        return Err(error(
            "KES-C015",
            format!(
                "external model resource '{resource}' exceeds the {} byte limit",
                MAX_EXTERNAL_MODEL_BYTES
            ),
            Some(&declaration.name),
            "file",
        ));
    }
    let actual_hash = format!("{:x}", Sha256::digest(bytes));
    if actual_hash != expected_hash {
        return Err(error(
            "KES-C016",
            format!(
                "external model resource '{resource}' hash mismatch: expected sha256:{expected_hash}, got sha256:{actual_hash}"
            ),
            Some(&declaration.name),
            "sha256",
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| {
        error(
            "KES-C017",
            format!("external model resource '{resource}' is not valid UTF-8"),
            Some(&declaration.name),
            "file",
        )
    })?;
    let library_parameters =
        validate_external_subcircuit_text(text, &entry, expected_pins.len(), &declaration.name)?;
    for parameter in &instance_parameters {
        if !library_parameters.contains(&parameter.name.to_ascii_lowercase()) {
            return Err(error(
                "KES-C014",
                format!(
                    "external parameter '{}' is not declared by '.SUBCKT {entry} PARAMS:'",
                    parameter.name
                ),
                Some(&declaration.name),
                "instance_parameters",
            ));
        }
    }

    let metadata = ExternalModelMetadata {
        resource,
        entry,
        pins: expected_pins,
        simulator,
        redistribution,
        instance_parameters,
    };
    Ok(ModelRef {
        name: declaration.name.clone(),
        kind,
        source: ModelSource::External,
        definition: ModelDefinition::ExternalSubcircuit { metadata },
        provenance: ModelProvenance {
            source,
            license,
            version,
            content_hash: format!("sha256:{actual_hash}"),
            simulator: match simulator {
                SimulatorCompatibility::Ngspice => "ngspice".to_string(),
                SimulatorCompatibility::NgspicePs => "ngspice_ps".to_string(),
            },
        },
    })
}

fn is_safe_identifier(value: &str) -> bool {
    let mut characters = value.chars();
    characters
        .next()
        .is_some_and(|character| character.is_ascii_alphabetic())
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn parse_external_parameter_definitions(
    value: Option<&str>,
    model_name: &str,
) -> Result<Vec<ExternalParameterDefinition>, SemanticDiagnostic> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.trim().is_empty() {
        return Err(error(
            "KES-C014",
            "external instance_parameters cannot be empty",
            Some(model_name),
            "instance_parameters",
        ));
    }
    let mut seen = BTreeSet::new();
    let mut definitions = Vec::new();
    for item in value.split(',') {
        if definitions.len() >= 32 {
            return Err(error(
                "KES-C014",
                "external subcircuits expose at most 32 typed instance parameters",
                Some(model_name),
                "instance_parameters",
            ));
        }
        let Some((name, unit_name)) = item.trim().split_once(':') else {
            return Err(error(
                "KES-C014",
                format!(
                    "invalid external instance parameter '{}'; expected Name:Unit",
                    item.trim()
                ),
                Some(model_name),
                "instance_parameters",
            ));
        };
        let name = name.trim();
        let unit_name = unit_name.trim();
        if !is_safe_identifier(name) {
            return Err(error(
                "KES-C014",
                format!("invalid external instance parameter name '{name}'"),
                Some(model_name),
                "instance_parameters",
            ));
        }
        let Some(unit) = crate::expression::parameter_unit(unit_name) else {
            return Err(error(
                "KES-C014",
                format!(
                    "unknown unit '{unit_name}' for external parameter '{name}'; use Ohm, F, H, V, A, Hz, s, W, J, ratio, percent or deg"
                ),
                Some(model_name),
                "instance_parameters",
            ));
        };
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(error(
                "KES-C014",
                format!("duplicate external instance parameter '{name}'"),
                Some(model_name),
                "instance_parameters",
            ));
        }
        definitions.push(ExternalParameterDefinition {
            name: name.to_string(),
            unit,
        });
    }
    Ok(definitions)
}

fn validate_external_subcircuit_text(
    text: &str,
    entry: &str,
    expected_pin_count: usize,
    model_name: &str,
) -> Result<BTreeSet<String>, SemanticDiagnostic> {
    let mut declarations = Vec::new();
    let mut declaration_parameters = Vec::new();
    let mut endings = 0usize;
    let mut scope = Vec::new();
    let statements = crate::model_resources::library_statements(text)
        .map_err(|message| error("KES-C017", message, Some(model_name), "file"))?;
    for line in &statements {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        let fields = trimmed.split_whitespace().collect::<Vec<_>>();
        if fields.first().is_some_and(|field| {
            matches!(
                field.to_ascii_lowercase().as_str(),
                ".control" | ".endc" | ".include" | ".inc" | ".lib" | ".end" | ".load" | ".osdi"
            )
        }) {
            return Err(error(
                "KES-C017",
                "external model libraries cannot contain control blocks, file dependencies or plug-in loading; supply a self-contained model library",
                Some(model_name),
                "file",
            ));
        }
        if fields
            .first()
            .is_some_and(|field| field.eq_ignore_ascii_case(".subckt"))
            && let Some(name) = fields.get(1)
        {
            if scope.len() >= 64 {
                return Err(error(
                    "KES-C017",
                    "external model nesting exceeds 64 levels",
                    Some(model_name),
                    "file",
                ));
            }
            scope.push(*name);
        }
        if fields
            .first()
            .is_some_and(|field| field.eq_ignore_ascii_case(".subckt"))
            && fields
                .get(1)
                .is_some_and(|name| name.eq_ignore_ascii_case(entry))
        {
            let body = &fields[2..];
            let split = body
                .iter()
                .position(|field| field.eq_ignore_ascii_case("params:") || field.contains('='))
                .unwrap_or(body.len());
            declarations.push(body[..split].to_vec());
            let mut parameters = BTreeSet::new();
            let mut previous = None;
            for field in &body[split..] {
                let field = field
                    .get(..7)
                    .filter(|prefix| prefix.eq_ignore_ascii_case("params:"))
                    .map_or(*field, |_| &field[7..]);
                if field.is_empty() {
                    continue;
                }
                if let Some((name, _)) = field.split_once('=') {
                    let name = name.trim();
                    if is_safe_identifier(name) {
                        parameters.insert(name.to_ascii_lowercase());
                    }
                    previous = None;
                } else if field == "=" {
                    if let Some(name) = previous.take() {
                        parameters.insert(name);
                    }
                } else if is_safe_identifier(field) {
                    previous = Some(field.to_ascii_lowercase());
                } else {
                    previous = None;
                }
            }
            declaration_parameters.push(parameters);
        }
        if fields
            .first()
            .is_some_and(|field| field.eq_ignore_ascii_case(".ends"))
        {
            let closed = scope.pop();
            if closed.is_none()
                || fields
                    .get(1)
                    .is_some_and(|name| !name.eq_ignore_ascii_case(closed.unwrap()))
            {
                return Err(error(
                    "KES-C017",
                    "external library has an unmatched or mismatched .ENDS",
                    Some(model_name),
                    "entry",
                ));
            }
            if closed.is_some_and(|name| name.eq_ignore_ascii_case(entry))
                && fields
                    .get(1)
                    .is_none_or(|name| name.eq_ignore_ascii_case(entry))
            {
                endings += 1;
            }
        }
    }
    if declarations.len() != 1 || endings != 1 || !scope.is_empty() {
        return Err(error(
            "KES-C017",
            format!(
                "external model must contain exactly one '.SUBCKT {entry}' and one matching '.ENDS {entry}'"
            ),
            Some(model_name),
            "entry",
        ));
    }
    let terminals = &declarations[0];
    if terminals.len() != expected_pin_count
        || terminals.iter().any(|terminal| {
            terminal.starts_with("params:")
                || terminal.contains('=')
                || terminal.chars().any(char::is_control)
        })
    {
        return Err(error(
            "KES-C012",
            format!(
                "external subcircuit '{entry}' declares {} positional terminals; expected {expected_pin_count}",
                terminals.len()
            ),
            Some(model_name),
            "pins",
        ));
    }
    Ok(declaration_parameters
        .into_iter()
        .next()
        .unwrap_or_default())
}

struct Metadata {
    version: String,
    license: String,
    source: String,
}

fn split_metadata(
    values: &[crate::ast::NamedValue],
    model_name: &str,
) -> Result<(Metadata, Vec<crate::ast::NamedValue>), SemanticDiagnostic> {
    let mut metadata = BTreeMap::new();
    let mut parameters = Vec::new();
    for value in values {
        let key = value.name.to_ascii_lowercase();
        if matches!(key.as_str(), "version" | "license" | "source") {
            if metadata.insert(key.clone(), value.value.clone()).is_some() {
                return Err(error(
                    "KES-C010",
                    format!("duplicate metadata field '{}'", value.name),
                    Some(model_name),
                    &value.name,
                ));
            }
        } else {
            parameters.push(value.clone());
        }
    }
    let version = metadata.remove("version").ok_or_else(|| {
        error(
            "KES-C010",
            "user model/subcircuit requires version metadata",
            Some(model_name),
            "version",
        )
    })?;
    let license = metadata.remove("license").ok_or_else(|| {
        error(
            "KES-C010",
            "user model/subcircuit requires license metadata",
            Some(model_name),
            "license",
        )
    })?;
    let source = metadata
        .remove("source")
        .unwrap_or_else(|| "user-defined".to_string());
    for (field, value) in [
        ("version", &version),
        ("license", &license),
        ("source", &source),
    ] {
        if value.is_empty()
            || !value
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || ". _+-/".contains(character))
        {
            return Err(error(
                "KES-C010",
                format!("unsafe or invalid {field} metadata '{value}'"),
                Some(model_name),
                field,
            ));
        }
    }
    Ok((
        Metadata {
            version,
            license,
            source,
        },
        parameters,
    ))
}

fn canonical_parameters(
    values: &[crate::ast::NamedValue],
    allowed: &[&str],
    model_name: &str,
) -> Result<BTreeMap<String, f64>, SemanticDiagnostic> {
    let mut parameters = BTreeMap::new();
    for value in values {
        let key = value.name.to_ascii_lowercase();
        if !allowed.contains(&key.as_str()) {
            return Err(error(
                "KES-C010",
                format!(
                    "unsupported parameter '{}' for '{}'; allowed parameters: {}",
                    value.name,
                    model_name,
                    allowed.join(", ")
                ),
                Some(model_name),
                &value.name,
            ));
        }
        let parsed = parse_si_value(&value.value).map_err(|reason| {
            error(
                "KES-C010",
                format!("invalid typed parameter '{}': {reason}", value.name),
                Some(model_name),
                &value.name,
            )
        })?;
        if parameters.insert(key, parsed).is_some() {
            return Err(error(
                "KES-C010",
                format!("duplicate parameter '{}'", value.name),
                Some(model_name),
                &value.name,
            ));
        }
    }
    Ok(parameters)
}

fn builtin_models() -> Vec<ModelRef> {
    vec![
        // Clean-room Kessetsu Gummel-Poon approximations fitted to public
        // datasheet anchors (hFE ranges, VBE(on), VCE(sat), and junction
        // capacitance limits). They carry common part names for convenience
        // but are not manufacturer models: full fT curves, thermal behavior,
        // noise, and safe-operating-area ratings are not modeled or enforced.
        datasheet_anchored_model_versioned(
            "2N3904",
            ComponentKind::BJT(BJTPolarity::NPN),
            ".model 2N3904 NPN (IS=1e-14 BF=300 NF=1 VAF=80 IKF=0.08 ISE=1.5e-14 NE=1.3 BR=4 NR=1 IKR=0.05 RB=10 RE=0.5 RC=1 CJE=8p VJE=0.75 MJE=0.33 CJC=4p VJC=0.75 MJC=0.33 TF=0.4n TR=150n XTB=1.5 EG=1.11 XTI=3)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "2N3906",
            ComponentKind::BJT(BJTPolarity::PNP),
            ".model 2N3906 PNP (IS=1e-14 BF=220 NF=1 VAF=50 IKF=0.08 ISE=1e-14 NE=1.5 BR=4 NR=1 IKR=0.05 RB=10 RE=0.5 RC=1.5 CJE=10p VJE=0.75 MJE=0.33 CJC=4.5p VJC=0.75 MJC=0.33 TF=0.5n TR=100n XTB=1.5 EG=1.11 XTI=3)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "2N2222",
            ComponentKind::BJT(BJTPolarity::NPN),
            ".model 2N2222 NPN (IS=2e-14 BF=220 NF=1 VAF=100 IKF=0.3 ISE=2e-14 NE=1.5 BR=5 NR=1 IKR=0.1 RB=10 RE=0.2 RC=0.5 CJE=25p VJE=0.75 MJE=0.33 CJC=8p VJC=0.75 MJC=0.33 TF=0.5n TR=100n XTB=1.5 EG=1.11 XTI=3)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "BC547",
            ComponentKind::BJT(BJTPolarity::NPN),
            ".model BC547 NPN (IS=2e-14 BF=350 NF=1 VAF=80 IKF=0.12 ISE=2e-14 NE=1.5 BR=5 NR=1 IKR=0.05 RB=10 RE=0.5 RC=0.5 CJE=12p VJE=0.75 MJE=0.33 CJC=4p VJC=0.6 MJC=0.33 TF=0.5n TR=80n XTB=1.5 EG=1.11 XTI=3)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "BC557",
            ComponentKind::BJT(BJTPolarity::PNP),
            ".model BC557 PNP (IS=1.5e-14 BF=320 NF=1 VAF=50 IKF=0.1 ISE=2e-14 NE=1.5 BR=5 NR=1 IKR=0.05 RB=10 RE=0.5 RC=0.5 CJE=12p VJE=0.75 MJE=0.33 CJC=6p VJC=0.6 MJC=0.33 TF=0.6n TR=80n XTB=1.5 EG=1.11 XTI=3)",
            "2.0.0",
        ),
        datasheet_anchored_model(
            "BD139",
            ComponentKind::BJT(BJTPolarity::NPN),
            ".model BD139 NPN (IS=1e-12 BF=150 NF=1 VAF=100 IKF=0.6 ISE=1e-13 NE=1.5 BR=5 NR=1 IKR=0.2 RB=1 RE=0.05 RC=0.1 CJE=150p VJE=0.75 MJE=0.33 CJC=40p VJC=0.6 MJC=0.4 TF=1n TR=100n XTB=1.5 EG=1.11 XTI=3)",
        ),
        datasheet_anchored_model(
            "BD140",
            ComponentKind::BJT(BJTPolarity::PNP),
            ".model BD140 PNP (IS=1e-12 BF=150 NF=1 VAF=100 IKF=0.6 ISE=1e-13 NE=1.5 BR=5 NR=1 IKR=0.2 RB=1 RE=0.05 RC=0.1 CJE=150p VJE=0.75 MJE=0.33 CJC=60p VJC=0.6 MJC=0.4 TF=1.2n TR=100n XTB=1.5 EG=1.11 XTI=3)",
        ),
        datasheet_anchored_model(
            "TIP31C",
            ComponentKind::BJT(BJTPolarity::NPN),
            ".model TIP31C NPN (IS=2e-12 BF=80 NF=1 VAF=100 IKF=1.5 ISE=1e-12 NE=1.6 BR=5 NR=1 IKR=0.5 RB=2 RE=0.05 RC=0.15 CJE=400p VJE=0.75 MJE=0.33 CJC=100p VJC=0.6 MJC=0.4 TF=20n TR=500n XTB=1.5 EG=1.11 XTI=3)",
        ),
        datasheet_anchored_model(
            "TIP32C",
            ComponentKind::BJT(BJTPolarity::PNP),
            ".model TIP32C PNP (IS=2e-12 BF=80 NF=1 VAF=100 IKF=1.5 ISE=1e-12 NE=1.6 BR=5 NR=1 IKR=0.5 RB=2 RE=0.05 RC=0.15 CJE=400p VJE=0.75 MJE=0.33 CJC=150p VJC=0.6 MJC=0.4 TF=25n TR=500n XTB=1.5 EG=1.11 XTI=3)",
        ),
        datasheet_anchored_model(
            "BC337",
            ComponentKind::BJT(BJTPolarity::NPN),
            ".model BC337 NPN (IS=4e-14 BF=300 NF=1 VAF=100 IKF=0.6 ISE=5e-14 NE=1.4 BR=10 NR=1 IKR=0.1 RB=5 RE=0.1 RC=0.2 CJE=40p VJE=0.75 MJE=0.33 CJC=12p VJC=0.6 MJC=0.4 TF=1.2n TR=20n XTB=1.5 EG=1.11 XTI=3)",
        ),
        verified_device_model(
            "KESSETSU_POWER_NPN_V1",
            ComponentKind::BJT(BJTPolarity::NPN),
            ".model KESSETSU_POWER_NPN_V1 NPN (Is=1e-12 Bf=80 Vaf=60 Cje=300p Cjc=150p Tf=1u Tr=5u)",
            "1.0.0",
        ),
        verified_device_model(
            "KESSETSU_POWER_PNP_V1",
            ComponentKind::BJT(BJTPolarity::PNP),
            ".model KESSETSU_POWER_PNP_V1 PNP (Is=1e-12 Bf=80 Vaf=60 Cje=300p Cjc=150p Tf=1u Tr=5u)",
            "1.0.0",
        ),
        datasheet_anchored_model_versioned(
            "1N4148",
            ComponentKind::Diode,
            ".model 1N4148 D (IS=2.5e-9 N=1.75 RS=0.6 BV=100 IBV=100u CJO=4p VJ=0.75 M=0.33 TT=20n)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "1N4007",
            ComponentKind::Diode,
            ".model 1N4007 D (IS=5e-9 N=1.8 RS=0.05 BV=1000 IBV=5u CJO=25p VJ=0.75 M=0.33 TT=2u)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "1N5819",
            ComponentKind::Diode,
            ".model 1N5819 D (IS=5e-6 N=1.15 RS=0.08 BV=40 IBV=1m CJO=110p VJ=0.35 M=0.4 TT=1n EG=0.69)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "1N4733A",
            ComponentKind::Diode,
            ".model 1N4733A D (Is=1e-14 Rs=5 N=1 Cjo=50p Tt=20n Bv=5.1 Ibv=49m Nbv=1.5)",
            "1.1.0",
        ),
        datasheet_anchored_model_versioned(
            "BZX84C3V3",
            ComponentKind::Diode,
            ".model BZX84C3V3 D (Is=1e-14 Rs=5 N=1 Cjo=60p Tt=20n Bv=3.3 Ibv=5m Nbv=2)",
            "1.1.0",
        ),
        datasheet_anchored_model_versioned(
            "BZX84C5V1",
            ComponentKind::Diode,
            ".model BZX84C5V1 D (Is=1e-14 Rs=8 N=1 Cjo=50p Tt=20n Bv=5.1 Ibv=5m Nbv=2)",
            "1.1.0",
        ),
        datasheet_anchored_model_versioned(
            "BZX84C12",
            ComponentKind::Diode,
            ".model BZX84C12 D (Is=1e-14 Rs=8 N=1 Cjo=35p Tt=20n Bv=12 Ibv=5m Nbv=1.5)",
            "1.1.0",
        ),
        datasheet_anchored_model_versioned(
            "LED_RED",
            ComponentKind::Diode,
            ".model LED_RED D (IS=1e-19 N=1.85 RS=5 BV=5 IBV=10u CJO=15p VJ=1.8 M=0.33 EG=1.9)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "LED_GREEN",
            ComponentKind::Diode,
            ".model LED_GREEN D (IS=5e-21 N=1.9 RS=5 BV=5 IBV=10u CJO=15p VJ=2.1 M=0.33 EG=2.2)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "LED_BLUE",
            ComponentKind::Diode,
            ".model LED_BLUE D (IS=1e-27 N=2.05 RS=6 BV=5 IBV=10u CJO=20p VJ=3.0 M=0.33 EG=2.8)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "LED_WHITE",
            ComponentKind::Diode,
            ".model LED_WHITE D (IS=1e-27 N=2.1 RS=6 BV=5 IBV=10u CJO=20p VJ=3.1 M=0.33 EG=2.9)",
            "2.0.0",
        ),
        // Power VDMOS models: capacitances Cgs/Cgdmax/Cgdmin/Cjo are in Farads.
        datasheet_anchored_model_versioned(
            "IRF540",
            ComponentKind::MOSFET(FETPolarity::NMOS),
            ".model IRF540 VDMOS (Rg=2.5 Vto=3.0 Kp=20 Lambda=0.01 Rd=35m Rs=10m Rb=15m Cgs=1.6n Cgdmax=1.8n Cgdmin=80p Cjo=600p Is=1e-12)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "IRF9540",
            ComponentKind::MOSFET(FETPolarity::PMOS),
            ".model IRF9540 VDMOS (pchan Rg=3 Vto=-3.2 Kp=9 Lambda=0.015 Rd=85m Rs=25m Rb=40m Cgs=1.2n Cgdmax=1.1n Cgdmin=80p Cjo=500p Is=1e-12)",
            "2.0.0",
        ),
        // Small-signal Level-1 MOSFETs: in Ngspice MOS1, CGSO and CGDO are in
        // F/m and multiply the default instance width W=100u (1e-4 m). Scaling
        // CGSO=250n/CGDO=50n yields Cgs_ov=25pF/Cgd_ov=5pF (Ciss ~33pF for
        // 2N7000) and CGSO=280n/CGDO=60n yields Cgs_ov=28pF/Cgd_ov=6pF (Ciss
        // ~37pF for BSS84), matching public datasheet ranges while preserving
        // true 4-terminal bulk-pin support.
        datasheet_anchored_model_versioned(
            "2N7000",
            ComponentKind::MOSFET(FETPolarity::NMOS),
            ".model 2N7000 NMOS (LEVEL=1 VTO=2.0 KP=0.25 LAMBDA=0.01 RD=0.8 RS=0.4 CBD=12p CBS=15p CGSO=250n CGDO=50n)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "BSS84",
            ComponentKind::MOSFET(FETPolarity::PMOS),
            ".model BSS84 PMOS (LEVEL=1 VTO=-1.6 KP=0.12 LAMBDA=0.015 RD=2.0 RS=1.0 CBD=12p CBS=15p CGSO=280n CGDO=60n)",
            "2.0.0",
        ),
        verified_device_model(
            "KESSETSU_PMOS_V1",
            ComponentKind::MOSFET(FETPolarity::PMOS),
            ".model KESSETSU_PMOS_V1 PMOS (Level=1 Vto=-4 Kp=8 Lambda=0.02 Rd=0.2 Rs=0.05)",
            "1.0.1",
        ),
        verified_device_model(
            "KESSETSU_SW_V1",
            ComponentKind::Switch,
            ".model KESSETSU_SW_V1 SW (vt=0.5 vh=0 ron=1 roff=1000000)",
            "1.0.0",
        ),
        datasheet_anchored_model_versioned(
            "2N5457",
            ComponentKind::JFET(JFETPolarity::NJF),
            ".model 2N5457 NJF (VTO=-1.8 BETA=1m LAMBDA=5m RD=10 RS=10 CGS=4p CGD=2p IS=1e-14)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "J2N5457",
            ComponentKind::JFET(JFETPolarity::NJF),
            ".model J2N5457 NJF (VTO=-1.8 BETA=1m LAMBDA=5m RD=10 RS=10 CGS=4p CGD=2p IS=1e-14)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "2N5460",
            ComponentKind::JFET(JFETPolarity::PJF),
            ".model 2N5460 PJF (VTO=-2.2 BETA=0.65m LAMBDA=5m RD=15 RS=15 CGS=5p CGD=2p IS=1e-14)",
            "2.0.0",
        ),
        datasheet_anchored_model_versioned(
            "J201",
            ComponentKind::JFET(JFETPolarity::NJF),
            ".model J201 NJF (VTO=-0.8 BETA=1m LAMBDA=5m RD=15 RS=15 CGS=3.5p CGD=1.5p IS=1e-14)",
            "2.0.0",
        ),
        subcircuit_model(
            "KESSETSU_OPAMP_V1",
            ModelSource::Builtin,
            "Kessetsu verified generic opamp",
            "Apache-2.0",
            "1.1.0",
            200_000.0,
            1_000_000.0,
        ),
        opamp_subcircuit_model_with_options(
            "KESSETSU_OPAMP_V2",
            ModelSource::Builtin,
            "Kessetsu verified rail-and-slew opamp".to_string(),
            "Apache-2.0".to_string(),
            "1.0.0".to_string(),
            200_000.0,
            1_000_000.0,
            1.0,
            1.0,
            Some(500_000.0),
            Some(50.0),
        ),
        opamp_subcircuit_model_with_options(
            "LM358",
            ModelSource::Builtin,
            "Kessetsu generic LM358 single-supply dual opamp".to_string(),
            "Apache-2.0".to_string(),
            "1.0.0".to_string(),
            100_000.0,
            1_000_000.0,
            1.5,
            0.02,
            Some(500_000.0),
            Some(50.0),
        ),
        opamp_subcircuit_model_with_options(
            "TL072",
            ModelSource::Builtin,
            "Kessetsu generic TL072 JFET-input opamp".to_string(),
            "Apache-2.0".to_string(),
            "1.0.0".to_string(),
            200_000.0,
            3_000_000.0,
            1.5,
            1.5,
            Some(13_000_000.0),
            Some(50.0),
        ),
    ]
}

fn datasheet_anchored_model(name: &str, kind: ComponentKind, directive: &str) -> ModelRef {
    datasheet_anchored_model_versioned(name, kind, directive, "1.0.0")
}

fn datasheet_anchored_model_versioned(
    name: &str,
    kind: ComponentKind,
    directive: &str,
    version: &str,
) -> ModelRef {
    model_ref(
        name,
        kind,
        ModelSource::Builtin,
        ModelDefinition::Device {
            directive: directive.to_string(),
        },
        "Kessetsu datasheet-anchored approximation (not a manufacturer model)".to_string(),
        "Apache-2.0".to_string(),
        version.to_string(),
    )
}

fn verified_device_model(
    name: &str,
    kind: ComponentKind,
    directive: &str,
    version: &str,
) -> ModelRef {
    model_ref(
        name,
        kind,
        ModelSource::Builtin,
        ModelDefinition::Device {
            directive: directive.to_string(),
        },
        "Kessetsu verified generic model".to_string(),
        "Apache-2.0".to_string(),
        version.to_string(),
    )
}

fn subcircuit_model(
    name: &str,
    source_kind: ModelSource,
    source: &str,
    license: &str,
    version: &str,
    gain: f64,
    bandwidth: f64,
) -> ModelRef {
    subcircuit_model_with_metadata(
        name,
        source_kind,
        source.to_string(),
        license.to_string(),
        version.to_string(),
        gain,
        bandwidth,
    )
}

#[allow(clippy::too_many_arguments)]
fn subcircuit_model_with_metadata(
    name: &str,
    source_kind: ModelSource,
    source: String,
    license: String,
    version: String,
    gain: f64,
    bandwidth: f64,
) -> ModelRef {
    opamp_subcircuit_model_with_options(
        name,
        source_kind,
        source,
        license,
        version,
        gain,
        bandwidth,
        0.0,
        0.0,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn opamp_subcircuit_model_with_options(
    name: &str,
    source_kind: ModelSource,
    source: String,
    license: String,
    version: String,
    gain: f64,
    bandwidth: f64,
    vdrop_high: f64,
    vdrop_low: f64,
    slew_rate: Option<f64>,
    rout: Option<f64>,
) -> ModelRef {
    // Preserve the unbuffered 1-ohm V1 linear macromodel for KESSETSU_OPAMP_V1 and
    // basic linear user declarations (used as the frozen reference by U2/U5 and legacy
    // SPICE tests), avoiding a 1 MOhm open-loop output impedance when rout is absent.
    let linear_v1_template =
        vdrop_high == 0.0 && vdrop_low == 0.0 && slew_rate.is_none() && rout.is_none();
    let rpole = if linear_v1_template || rout.is_none() {
        1.0
    } else {
        1.0e6
    };
    let pole_capacitance = gain / (std::f64::consts::TAU * bandwidth * rpole);
    let pole_node = if rout.is_some() { "n_pole" } else { "out" };
    let gain_str = format_spice_number(gain);
    let pole_cap_str = format_spice_number(pole_capacitance);
    let ref_node = if linear_v1_template { "0" } else { "mid" };

    let gain_stage = if let Some(sr) = slew_rate {
        let slew_drive = sr * pole_capacitance * rpole;
        let slew_drive_str = format_spice_number(slew_drive);
        format!(
            "BGAIN n_int mid V=(v({pole_node})-v(mid))+{slew_drive_str}*tanh(({gain_str}*(v(in_p)-v(in_n))-(v({pole_node})-v(mid)))/{slew_drive_str})"
        )
    } else {
        format!("EGAIN n_int {ref_node} in_p in_n {gain_str}")
    };

    let rpole_str = if rpole == 1.0 { "1" } else { "1e6" };
    let pole_stage =
        format!("RPOLE n_int {pole_node} {rpole_str}\nCPOLE {pole_node} {ref_node} {pole_cap_str}");

    let clamp_stage = {
        let min_span = vdrop_high + vdrop_low;
        let rails = if vdrop_high > 0.0 || vdrop_low > 0.0 {
            let vdrop_high_str = format_spice_number(vdrop_high);
            let vdrop_low_str = format_spice_number(vdrop_low);
            let min_span_str = format_spice_number(min_span);
            let high_expr = if vdrop_high > 0.0 {
                format!("v(vcc)-{vdrop_high_str}")
            } else {
                "v(vcc)".to_string()
            };
            let low_expr = if vdrop_low > 0.0 {
                format!("v(vee)+{vdrop_low_str}")
            } else {
                "v(vee)".to_string()
            };
            format!(
                "BRAIL_P vcc_lim 0 V=v(vcc)-v(vee)>{min_span_str}?{high_expr}:0.5*(v(vcc)+v(vee))\nBRAIL_N vee_lim 0 V=v(vcc)-v(vee)>{min_span_str}?{low_expr}:0.5*(v(vcc)+v(vee))"
            )
        } else {
            "BRAIL_P vcc_lim 0 V=v(vcc)>v(vee)?v(vcc):0.5*(v(vcc)+v(vee))\nBRAIL_N vee_lim 0 V=v(vcc)>v(vee)?v(vee):0.5*(v(vcc)+v(vee))".to_string()
        };
        let dclamp_n = if linear_v1_template { "0.001" } else { "0.01" };
        format!(
            "DCLP_P {pole_node} vcc_lim DCLAMP\nDCLP_N vee_lim {pole_node} DCLAMP\n{rails}\n.model DCLAMP D (Is=1e-15 N={dclamp_n})"
        )
    };

    let rout_stage = if let Some(r_out) = rout {
        let rout_str = format_spice_number(r_out);
        format!("\nEOUT out_int 0 n_pole 0 1\nROUT out_int out {rout_str}")
    } else {
        String::new()
    };

    let mid_stage = if linear_v1_template {
        String::new()
    } else {
        "BMID mid 0 V=0.5*(v(vcc)+v(vee))\n".to_string()
    };

    let directive = format!(
        ".subckt {name} in_p in_n vcc vee out\n{mid_stage}{gain_stage}\n{pole_stage}\n{clamp_stage}{rout_stage}\nRLOAD out 0 1e9\n.ends {name}"
    );

    model_ref(
        name,
        ComponentKind::OpAmp,
        source_kind,
        ModelDefinition::Subcircuit {
            directive,
            pins: vec!["in_p", "in_n", "vcc", "vee", "out"]
                .into_iter()
                .map(str::to_string)
                .collect(),
        },
        source,
        license,
        version,
    )
}

#[allow(clippy::too_many_arguments)]
fn model_ref(
    name: &str,
    kind: ComponentKind,
    source_kind: ModelSource,
    definition: ModelDefinition,
    source: String,
    license: String,
    version: String,
) -> ModelRef {
    let hash = content_hash(definition_text(&definition));
    ModelRef {
        name: name.to_string(),
        kind,
        source: source_kind,
        definition,
        provenance: ModelProvenance {
            source,
            license,
            version,
            content_hash: hash,
            simulator: SIMULATOR_CAPABILITY.to_string(),
        },
    }
}

fn definition_text(definition: &ModelDefinition) -> &str {
    match definition {
        ModelDefinition::Device { directive } | ModelDefinition::Subcircuit { directive, .. } => {
            directive
        }
        ModelDefinition::ExternalSubcircuit { .. } => {
            unreachable!("external model hashes are computed from separately bound bytes")
        }
    }
}

fn content_hash(content: &str) -> String {
    let digest = Sha256::digest(content.as_bytes());
    format!("sha256:{digest:x}")
}

fn error(
    code: &str,
    message: impl Into<String>,
    component: Option<&str>,
    field: &str,
) -> SemanticDiagnostic {
    SemanticDiagnostic {
        code: code.to_string(),
        message: message.into(),
        component: component.map(str::to_string),
        field: Some(field.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::{CompileOptions, compile_source};

    #[test]
    fn builtin_models_include_classic_phase6_semiconductors() {
        let cases = [
            ("1N5819", ComponentKind::Diode, "IS=5e-6"),
            ("1n5819", ComponentKind::Diode, "BV=40"),
            ("BC547", ComponentKind::BJT(BJTPolarity::NPN), "BF=350"),
            ("BC557", ComponentKind::BJT(BJTPolarity::PNP), "BF=320"),
            (
                "2N7000",
                ComponentKind::MOSFET(FETPolarity::NMOS),
                "VTO=2.0",
            ),
            (
                "BSS84",
                ComponentKind::MOSFET(FETPolarity::PMOS),
                "VTO=-1.6",
            ),
            ("J201", ComponentKind::JFET(JFETPolarity::NJF), "VTO=-0.8"),
        ];

        for (name, expected_kind, expected_param) in cases {
            let model = builtin_model(name)
                .unwrap_or_else(|| panic!("expected built-in model '{name}' to exist"));
            assert_eq!(model.kind, expected_kind, "kind mismatch for {name}");
            assert_eq!(model.source, ModelSource::Builtin);
            let ModelDefinition::Device { directive } = &model.definition else {
                panic!("expected device directive for {name}");
            };
            assert!(
                directive.contains(expected_param),
                "directive for {name} missing '{expected_param}': {directive}"
            );
        }
    }

    #[test]
    fn classic_phase6_models_compile_and_generate_spice() {
        let source = "\
net GND
net VCC
net N1
net N2
net N3
net N4
net N5
net N6
source V1 12V
diode D1 1N5819
transistor Q1 npn BC547
transistor Q2 pnp BC557
mosfet M1 2N7000
mosfet M2 BSS84
jfet J1 J201
resistor R1 1k
resistor R2 1k
resistor R3 1k
resistor R4 1k
resistor R5 1k
resistor R6 1k
connect V1.plus to VCC
connect V1.minus to GND
connect D1.p1 to VCC
connect D1.p2 to N1
connect R1.p1 to N1
connect R1.p2 to GND
connect Q1.c to N2
connect Q1.b to N1
connect Q1.e to GND
connect R2.p1 to VCC
connect R2.p2 to N2
connect Q2.e to VCC
connect Q2.b to N2
connect Q2.c to N3
connect R3.p1 to N3
connect R3.p2 to GND
connect M1.d to N4
connect M1.g to N3
connect M1.s to GND
connect R4.p1 to VCC
connect R4.p2 to N4
connect M2.s to VCC
connect M2.g to N4
connect M2.d to N5
connect R5.p1 to N5
connect R5.p2 to GND
connect J1.d to N6
connect J1.g to GND
connect J1.s to R6.p1
connect R6.p2 to GND
resistor R7 1k
connect R7.p1 to VCC
connect R7.p2 to N6
simulate op
";
        let report = compile_source(source, CompileOptions::default());
        assert!(!report.has_errors(), "{:?}", report.diagnostics);
        let ir = report.ir.expect("IR should compile");
        for model_name in ["1N5819", "BC547", "BC557", "2N7000", "BSS84", "J201"] {
            assert!(
                ir.model_manifest
                    .models
                    .iter()
                    .any(|entry| entry.name == model_name),
                "missing {model_name} in model manifest"
            );
        }
        let spice = report.spice_netlist.expect("SPICE should generate");
        assert!(spice.contains(".model 1N5819 D ("), "{spice}");
        assert!(spice.contains(".model BC547 NPN ("), "{spice}");
        assert!(spice.contains(".model BC557 PNP ("), "{spice}");
        assert!(spice.contains(".model 2N7000 NMOS ("), "{spice}");
        assert!(spice.contains(".model BSS84 PMOS ("), "{spice}");
        assert!(spice.contains(".model J201 NJF ("), "{spice}");
        assert!(spice.contains("@J_J1[id]"), "{spice}");
    }

    #[test]
    fn everyday_leds_irf9540_and_asymmetric_opamps_compile_and_generate_spice() {
        let source = "\
net GND
net VCC
net N_LED
net N_PMOS
net OUT_LM
net OUT_TL
source V1 5V
diode D1 LED_RED
diode D2 LED_GREEN
diode D3 LED_BLUE
diode D4 LED_WHITE
mosfet M1 IRF9540
opamp U1 LM358
opamp U2 TL072
resistor R1 220
resistor R2 1k
resistor RF1 10k
resistor RG1 10k
connect V1.plus to VCC
connect V1.minus to GND
connect D1.p1 to VCC
connect D1.p2 to N_LED
connect D2.p1 to VCC
connect D2.p2 to N_LED
connect D3.p1 to VCC
connect D3.p2 to N_LED
connect D4.p1 to VCC
connect D4.p2 to N_LED
connect R1.p1 to N_LED
connect R1.p2 to GND
connect M1.s to VCC
connect M1.g to GND
connect M1.d to N_PMOS
connect R2.p1 to N_PMOS
connect R2.p2 to GND
connect U1.in_p to N_LED
connect U1.in_n to N_PMOS
connect U1.vcc to VCC
connect U1.vee to GND
connect U1.out to OUT_LM
connect RF1.p1 to OUT_LM
connect RF1.p2 to N_PMOS
connect RG1.p1 to OUT_LM
connect RG1.p2 to GND
connect U2.in_p to N_LED
connect U2.in_n to OUT_TL
connect U2.vcc to VCC
connect U2.vee to GND
connect U2.out to OUT_TL
simulate op
";
        let report = compile_source(source, CompileOptions::default());
        assert!(!report.has_errors(), "{:?}", report.diagnostics);
        let ir = report.ir.expect("IR should compile");
        for model_name in [
            "LED_RED",
            "LED_GREEN",
            "LED_BLUE",
            "LED_WHITE",
            "IRF9540",
            "LM358",
            "TL072",
        ] {
            assert!(
                ir.model_manifest
                    .models
                    .iter()
                    .any(|entry| entry.name == model_name),
                "missing {model_name} in model manifest"
            );
        }
        let spice = report.spice_netlist.expect("SPICE should generate");
        assert!(spice.contains(".model LED_RED D ("), "{spice}");
        assert!(spice.contains(".model LED_GREEN D ("), "{spice}");
        assert!(spice.contains(".model LED_BLUE D ("), "{spice}");
        assert!(spice.contains(".model LED_WHITE D ("), "{spice}");
        assert!(spice.contains(".model IRF9540 VDMOS (pchan "), "{spice}");
        assert!(
            spice.contains(".subckt LM358 in_p in_n vcc vee out"),
            "{spice}"
        );
        assert!(
            spice.contains("BMID mid 0 V=0.5*(v(vcc)+v(vee))"),
            "{spice}"
        );
        assert!(spice.contains("v(vee)+0.02"), "{spice}");
        assert!(
            spice.contains(".subckt TL072 in_p in_n vcc vee out"),
            "{spice}"
        );
        assert!(spice.contains("v(vee)+1.5"), "{spice}");
        assert!(spice.contains("@M_M1[id]"), "{spice}");
    }
}
