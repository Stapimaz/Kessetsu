//! Markdown test report: the measured column of a performance table.
//!
//! Pure formatting over an evaluated assertion report. Frontends own file
//! writes; this never runs a simulator or re-evaluates measurements.

use crate::ir::{CircuitIR, SIUnit};
use crate::sim_result::{AssertionReport, AssertionStatus};

/// Identity of what was tested, supplied by the frontend.
pub struct ReportContext<'a> {
    pub design: &'a str,
    pub design_sha256: &'a str,
    /// For example "bench `bench.kess` (sha256:...)" or "inline assertions".
    pub requirement_authority: &'a str,
    pub simulator_version: &'a str,
    pub kessetsu_version: &'a str,
}

/// A value with an engineering prefix and four significant digits.
pub fn readable_quantity(value: f64, unit: SIUnit) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let (scaled, prefix) = match unit {
        SIUnit::Ratio | SIUnit::Percent | SIUnit::Degree => (value, ""),
        _ => {
            let magnitude = value.abs();
            if magnitude == 0.0 || (1.0..1e3).contains(&magnitude) {
                (value, "")
            } else if magnitude >= 1e9 {
                (value / 1e9, "G")
            } else if magnitude >= 1e6 {
                (value / 1e6, "M")
            } else if magnitude >= 1e3 {
                (value / 1e3, "k")
            } else if magnitude >= 1e-3 {
                (value * 1e3, "m")
            } else if magnitude >= 1e-6 {
                (value * 1e6, "µ")
            } else if magnitude >= 1e-9 {
                (value * 1e9, "n")
            } else {
                (value * 1e12, "p")
            }
        }
    };
    let decimals = match scaled.abs() {
        magnitude if magnitude >= 100.0 => 1,
        magnitude if magnitude >= 10.0 => 2,
        _ => 3,
    };
    let mut number = format!("{scaled:.decimals$}");
    if number.contains('.') {
        number = number
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
    }
    let suffix = match unit {
        SIUnit::Ohm => " Ω",
        SIUnit::Farad => " F",
        SIUnit::Henry => " H",
        SIUnit::Volt => " V",
        SIUnit::Ampere => " A",
        SIUnit::Hertz => " Hz",
        SIUnit::Second => " s",
        SIUnit::Watt => " W",
        SIUnit::Joule => " J",
        SIUnit::Siemens => " S",
        SIUnit::Percent => " %",
        SIUnit::Degree => "°",
        SIUnit::Ratio => "",
    };
    if prefix.is_empty() {
        format!("{number}{suffix}")
    } else {
        format!("{number} {prefix}{}", suffix.trim_start())
    }
}

fn status_label(status: AssertionStatus) -> &'static str {
    match status {
        AssertionStatus::Pass => "PASS",
        AssertionStatus::Fail => "FAIL",
        AssertionStatus::Error => "ERROR",
        AssertionStatus::Skipped => "SKIPPED",
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// Renders the report as GitHub-flavored Markdown.
pub fn markdown_report(
    context: &ReportContext<'_>,
    circuit: &CircuitIR,
    assertions: &AssertionReport,
) -> String {
    let summary = &assertions.summary;
    let mut out = String::new();
    out.push_str("# Kessetsu test report\n\n");
    out.push_str(&format!(
        "- **Design:** `{}` ({})\n- **Requirements:** {}\n- **Simulator:** {}; Kessetsu {}\n- **Result:** {} of {} checks passed",
        cell(context.design),
        context.design_sha256,
        context.requirement_authority,
        cell(context.simulator_version),
        context.kessetsu_version,
        summary.passed,
        summary.total
    ));
    if summary.failed + summary.errors + summary.skipped > 0 {
        out.push_str(&format!(
            " ({} failed, {} errors, {} skipped)",
            summary.failed, summary.errors, summary.skipped
        ));
    }
    out.push_str("\n\n## Performance\n\n");
    out.push_str("| Code | Check | Limit | Simulated | Hand calculation | Status |\n");
    out.push_str("|---|---|---|---|---|---|\n");
    for result in &assertions.assertions {
        let measured = match result.actual {
            Some(value) => readable_quantity(value, result.unit),
            None => result
                .message
                .clone()
                .unwrap_or_else(|| "not available".to_string()),
        };
        out.push_str(&format!(
            "| {} | `{}({})` | {} {} | {} |  | {} |\n",
            result.code,
            cell(&result.metric),
            cell(&result.signal),
            cell(&result.comparator),
            readable_quantity(result.threshold, result.unit),
            cell(&measured),
            status_label(result.status)
        ));
    }

    if !circuit.model_manifest.models.is_empty() {
        out.push_str(
            "\n## Device models\n\n| Model | Source | License | Version |\n|---|---|---|---|\n",
        );
        for model in &circuit.model_manifest.models {
            out.push_str(&format!(
                "| `{}` | {} | {} | {} |\n",
                cell(&model.name),
                cell(&model.provenance.source),
                cell(&model.provenance.license),
                cell(&model.provenance.version)
            ));
        }
    }

    out.push_str(
        "\n## Scope\n\nThese values are simulation results for this circuit, these device models and the stated \
analyses at the simulator's nominal temperature. They do not cover part-to-part spread, component \
tolerances, temperature drift or thermal runaway, safe operating area, PCB parasitics or a real \
load's reactance unless a check above measures them. Fill the hand-calculation column yourself.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_quantities_use_four_significant_digits() {
        assert_eq!(readable_quantity(1141.893101, SIUnit::Ratio), "1141.9");
        assert_eq!(readable_quantity(2.697674, SIUnit::Watt), "2.698 W");
        assert_eq!(readable_quantity(20673.598, SIUnit::Ohm), "20.67 kΩ");
        assert_eq!(readable_quantity(280297.148, SIUnit::Hertz), "280.3 kHz");
        assert_eq!(readable_quantity(1.11716, SIUnit::Percent), "1.117 %");
        assert_eq!(readable_quantity(-8.62306, SIUnit::Volt), "-8.623 V");
        assert_eq!(readable_quantity(0.0034, SIUnit::Volt), "3.4 mV");
        assert_eq!(readable_quantity(2.0, SIUnit::Ohm), "2 Ω");
    }
}
