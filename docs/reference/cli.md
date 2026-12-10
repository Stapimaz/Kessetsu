# Kessetsu CLI Reference

The Kessetsu CLI sends `.kess` source or supported SPICE netlists through the shared Rust compilation pipeline and provides ERC, SPICE generation, Ngspice execution, requirement testing, automatic schematic rendering, and EDA/BOM export commands. Human output is intended for people; versioned JSON output and the built-in MCP server (`kess mcp`) are intended for AI agents and automation.

See the [agent design workflow](../guides/agent-workflow.md) for the disciplined `.kessreq` → `check` → `test` → `render` → `export` loop, and the [SPICE import guide](../guides/spice-import.md) for direct SPICE input and `kess import`. Kessetsu also provides `kess study create/plan/run/export/package` ([study guide](../guides/parameter-studies.md)) and `kess fit evaluate` ([fitting guide](../guides/model-fitting.md)).

Kessetsu 1.3.0+ uses compile contract v9 and supports typed parameters, reusable blocks,
local external devices, physical-part metadata and schematic navigation identities.

## Usage

```bash
kess [--format human|json] [--schema-version kessetsu.cli.v1] \
  [--input auto|kess|spice] \
  [--include ast,ir,graph,spice,datasets,simulation,models,raw-log,effective-source] \
  [--param NAME=VALUE] <COMMAND> [OPTIONS] [FILE]
```

`--format` and `--input` are true global options and can appear before or after the subcommand:

```bash
kess --format json check examples/rc_low_pass.kess
kess check filter.cir --format json
kess test - --input spice --requirements limits.kessreq --format json < filter.cir
```

`--input auto` (the default) treats `.cir`, `.sp`, `.spice`, `.net`, `.ckt`, and `.cki` files—as well as stdin containing SPICE dot directives—as SPICE netlists, converting them through the canonical importer before running the requested command. Use `--include effective-source` on JSON calls when you want the converted `.kess` text alongside the result.

`--schema-version` and `--include` are also global options. `--include` accepts a comma-separated list or repeated uses. An unknown schema version is rejected with `KES-F002` and exit code `2` before the source is read or any output is created.

## Capability discovery

```bash
kess capabilities
kess capabilities --format json
```

The human form is a short installed-build summary. JSON returns the deterministic
`kessetsu.capabilities.v1` manifest inside the ordinary `kessetsu.cli.v1` envelope. It lists
the exact product version, domain-contract versions, top-level command behavior, calculator IDs,
supported structural/component keywords, analyses, measurement names, waveform families, export capabilities,
workload limits, documentation links and a safe agent workflow. Export entries come from the
same Core catalog used by `export`; measurement names come from the evaluator's supported
metric catalog, so discovery is not a second hand-maintained feature list.

Capability discovery reads no circuit, launches no simulator and writes no files. It describes
entry points rather than replacing the language and measurement references; detailed argument,
unit, interpolation and model semantics remain in the linked documentation.

## Root parameter inputs

Kessetsu 1.2.0 accepts repeated `--param NAME=VALUE` on `check`, `compile`, `simulate`,
`test`, `render` and `export`. This is not available in published 1.1.0.

```bash
kess test filter.kess --param frequency=2kHz --param amplitude=2V --format json
kess compile - --param frequency=2kHz --format json --include effective-source,ir < filter.kess
```

Names refer only to declared root `param` quantities, are case-sensitive and cannot be
repeated. Values are numeric literals with optional compatible units; whole-literal
shorthand uses the declaration's unit. Keep formulas in source, not in `--param`.
Dependent defaults are recalculated. Invalid names, units, expressions or duplicate inputs
fail before output writes or simulator launch. Module values use existing `use` overrides;
CLI inputs cannot address a flattened instance path. `tool` calculations reject `--param`.

The source file is never edited. `--include effective-source` returns `debug.effective_source`:
ordinary editable `.kess` with only supplied root defaults replaced, preserving dependent
formulas, module defaults and unrelated comments/formatting. Without overrides it returns
the original source. Save or share this effective source to reproduce the used settings;
the original source alone still contains its original defaults. Materialized external-model
references remain source-relative: retain their resource directory when saving elsewhere.
`--include ir` records original defaults, supplied inputs and resolved quantities in
`debug.ir.parameter_manifest`. Human output lists effective root inputs on stderr; default
JSON remains compact. Independent `.kessreq` bytes and limits are never changed.

## Circuit tools

The tools calculate nominal values and generate ordinary editable `.kess` circuits. `divider`
and `rc-lowpass` require **CLI 1.1.0 or newer**, while `non-inverting-opamp` and
`zener-regulator` require **CLI 1.6.0 or newer**. Older installations can use the install guide
to update.

```bash
kess tool divider --vin 12V --target 3V --lower 10k --load 10k --values exact --output divider.kess
kess tool rc-lowpass --cutoff 1kHz --resistance 1k --values e12 --output filter.kess
kess tool non-inverting-opamp --gain 10 --r1 10k --vin 0.5V --supply 15V --values e24 --output opamp.kess
kess tool zener-regulator --vin 12V --vz 5.1V --iload 10mA --values exact --output zener.kess
kess simulate divider.kess
kess export filter.kess --target kicad
```

`--values exact|e12|e24` selects nearest nominal component values (default E24), independently
for each designed component. An omitted `--load` means an open load. A load value is never rounded.
The RC calculation assumes an ideal source and high-impedance output.

No file is written unless `--output path.kess` is supplied. Existing outputs require `--force`.
Invalid units, nonpositive values, an impossible divider target and unrepresentable calculations
produce exit code `2`. `--format json` uses the existing CLI envelope with an additional
`calculation` field (`kessetsu.tool.v1`): normalized inputs, ideal/selected components, results
with units, equations, assumptions, editable source, and a ready-to-open `share_url` (`https://kessetsu.com/#kessetsu=1...`). Calculations are analytical, not
simulation PASS claims. Use normal `simulate`, `test`, `render`, `share` and `export` commands on the
generated source to continue. Source builds expose command details through `kess tool --help`.

## Research data

Development builds can preview instrument-style CSV, preserve an explicitly mapped and
unit-normalized dataset, and compare two imported scalar datasets without launching a
simulator:

```bash
kess data preview capture.csv --delimiter semicolon --decimal comma --skip-records 2 --format json
kess data import capture.csv --mapping capture.kessimport.json --output capture.kessdata.json
kess simulate circuit.kess --format json --include simulation > simulation.json
kess data from-simulation simulation.json --mapping circuit.kesssim.json \
  --output simulation.kessdata.json
kess data compare capture.kessdata.json --reference reference.kessdata.json \
  --mapping comparison.kesscompare.json --output residuals.json --format json
```

Preview never guesses a final mapping. Import records the original CSV bytes, SHA-256,
column/unit mapping, normalized SI values, metadata and skipped-row reasons in
`kessetsu.research-data.v1`. Compare uses an explicit signal mapping, interpolation and
coverage policy and writes the point-by-point residual evidence plus bias, MAE, RMSE and
maximum absolute error. Default JSON stdout stays compact; `--include datasets` includes
the complete imported arrays or comparison points.

`data from-simulation` accepts either raw `kessetsu.simulation.v1` JSON or a
`kessetsu.cli.v1` envelope produced with `--include simulation`. It applies the same
Core-owned projection as the Web research-data workflow and records the solver, result hash,
analysis index and vector mapping. Operating-point results have no comparison axis and are
rejected. The explicit simulation include contains the complete typed result, including raw
simulator logs and artifact paths; review it before sharing. Use the smaller `datasets`
include when that provenance is not needed.

Existing outputs require `--force`, and an output may never alias a CSV, mapping, dataset
or reference input. Data commands reject `--param` and return exit code `2` for invalid
data, mappings, identity checks or file operations. They compare real scalar signals.
Finite fitting is a separate command over completed study results; direct arbitrary
study-result comparison and Web import are not implied.
See the [research-data guide](../guides/research-data.md) for mapping schemas, locale and
unit rules, missing-data behavior, comparison semantics, provenance and limits.

## Finite parameter fitting

Development builds can score candidates from a completed parameter study against explicit
calibration and holdout-validation datasets:

```bash
kess fit evaluate study-results.json --spec model.kessfit.json \
  --data calibration=capture.kessdata.json \
  --data validation=holdout.kessdata.json \
  --output fit-result.json --format json
```

The specification binds 1-8 fitted parameters to existing study axes and 2-32 observations
to exact revision, temperature and optional non-fit conditions. At least one calibration and
one validation observation are required. Selection uses only calibration scores; validation
is reported separately and cannot change the selected candidate. Failed observations, full
residual comparisons, masks, boundary hits and near-equivalent candidates remain in the
`kessetsu.fit-result.v1` artifact.

Default stdout is a compact candidate summary. `--include datasets` also places complete
residual evidence in stdout; the output artifact is always complete. Existing output requires
`--force`, but cannot alias any input. The command rejects global `--param` and returns exit
code `2` with `KES-R002` on invalid input or file operations. See the
[fitting guide](../guides/model-fitting.md) for the specification, dimensionless score and
interpretation limits.

## Stdin and File-Free Agent Use

When the file path is `-`, Kessetsu reads source from stdin:

```bash
kess check - --format json < circuit.kess
kess compile - --format json --include spice < circuit.kess
kess simulate - --format json < circuit.kess
kess test - --format json < circuit.kess
```

With stdin, `compile`, `simulate`, and `test` do not write a SPICE file into the working directory unless an explicit `--output` is provided. Use `--include spice` when a JSON `compile` call needs the generated netlist. Human-mode `compile -` prints the netlist to stdout. To retain an artifact, provide an output such as `--output result.spice`; the normal safe-overwrite contract still applies.

Side-effect-free stdin plus JSON is idempotent for agent retries: the same source, options, and deterministic simulator result produce a byte-for-byte identical envelope. A caller that requests file output must use `--force` when intentionally replacing an existing artifact.

## Commands

### `check`

Runs parsing, semantic validation, and ERC without producing a file.

```bash
kess check examples/rc_low_pass.kess
```

### `compile`

Generates a SPICE netlist after all checks pass.

```bash
kess compile examples/rc_low_pass.kess
kess compile examples/rc_low_pass.kess --output build/rc-low-pass.spice
```

The default destination is the source path with a `.spice` extension. A netlist that Kessetsu generated earlier (its first line is `* Kessetsu Generated SPICE Netlist`) is refreshed on the next run, so editing a design and running it again needs no extra flag. Any other existing file is never overwritten silently; replacing it requires `--force`:

```bash
kess compile examples/rc_low_pass.kess --output hand-written.spice --force
```

The `--output` path is resolved relative to the working directory. If the destination is the source file itself, the operation is rejected even with `--force`. The CLI does not create missing parent directories automatically.

### `simulate`

Compiles the source, writes the SPICE file under the same output policy, and runs Ngspice in batch mode through the shared simulation runner. The runner probes the executable version, creates a unique temporary directory for every run, and applies a default 120-second timeout; a run that exceeds it is stopped and reported as `KES-S002` with the limit it hit. A failed simulator process status or fatal/error output returns exit code `3`. Human and JSON renderers use the same typed `SimulationResult`; raw simulator logs appear only through explicit `--include raw-log`.

The language supports `op`, `tran`, `ac`, and `dc` sweeps of independent voltage/current sources. Analysis arguments and physical units are validated during semantic conversion. Operating-point, transient, and AC analyses are unique; DC sweeps are unique per source. Unsupported, malformed, or ambiguous repeated analyses produce source-located `KES-C009`, and the simulator does not start.

```bash
kess simulate examples/rc_low_pass.kess --force
kess simulate examples/rc_low_pass.kess --measure "upper_cutoff(V(OUT),V(IN))" --measure "gain_at(V(OUT),V(IN),100Hz)" --format json --force
```

Repeatable `--measure <EXPR>` flags evaluate supported measurement expressions (using the same syntax and Core evaluator as `assert` metrics, without a comparator or threshold) directly into the top-level `measurements` map. When a circuit runs an Operating Point (`simulate op`) analysis and `measurements` would otherwise be empty, JSON output automatically populates `V(<net>)` and `I(<comp>)` scalars from the operating-point dataset.

### `test`

Evaluates source assertions after compilation and simulation. A simulation failure returns exit code `3`; an unsuccessful assertion result returns exit code `4`. A source with no assertions fails before simulator launch with `KES-T000` and exit code `4`; use `simulate` when no verification contract is intended.

```bash
kess test examples/rc_low_pass.kess --force
```

For a supervised agent or CI loop, keep requirements outside the editable design and pass an assertion-only `.kessreq` file:

```bash
kess test design.kess --requirements limits.kessreq --format json --force
kess test design.kess --requirements limits.kessreq \
  --requirements-sha256 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef \
  --format json --force
```

External requirements use `kessetsu.requirements.v1`, allow only comments and `assert` statements, and are compiled by the same Core assertion semantics. The design must contain no inline assertions when `--requirements` is present; mixed ownership fails with `KES-R003`. JSON records the exact-byte SHA-256, count, and whether the caller pinned an expected digest. A mismatched or malformed digest fails with `KES-R004` before simulation. Hashes identify exactly which file was used; they separate ownership for review and CI, they do not stop someone with write access from changing both the file and the expected digest.

#### Human-owned benches (`--bench`)

A `.kessreq` file fixes the limits, but the design still owns its supplies, input, load and analysis window. A bench moves all of that to the evaluator. The bench is an ordinary `.kess` circuit plus one top-level line naming the design under test:

```kessetsu
// bench.kess: owned by the evaluator
dut Regulator
net GND
net VIN
net VOUT
source VS 12V
resistor RLOAD 1k
use Regulator U1
connect VS.plus to VIN
connect VS.minus to GND
connect U1.vin to VIN
connect U1.vout to VOUT
connect U1.gnd to GND
connect RLOAD.p1 to VOUT
connect RLOAD.p2 to GND
simulate op
assert value(V(VOUT)) > 4.9V
assert value(V(VOUT)) < 5.3V
```

```bash
kess test design.kess --bench bench.kess --format json --force
kess test design.cir --bench bench.kess --bench-sha256 <64 hex digits> --format json --force
```

The design file supplies `module Regulator(vin, vout, gnd) { ... }` and any `model`, `subcircuit`, `external_subcircuit` or `model_include` declarations. It may also be a SPICE netlist whose `.SUBCKT` becomes the module. Only those declarations are composed into the bench; the design's own top-level sources, analyses and assertions are ignored (`KES-B004`, info), so an agent can keep a scratch harness in the same file.

Inside every instance of a `dut` module, the default policy forbids independent sources (`source`, `current_source`), ideal controlled sources (`vcvs`, `vccs`, `ccvs`, `cccs`), models declared by the design itself (`custom_model`), initial conditions on internal nets (`initial`) and non-positive resistor, capacitor or inductor values (`nonphysical_value`). Built-in models, exact-version packages and models declared in the bench remain usable, so a bench can supply vetted part models. Adjust the policy on the `dut` line:

```kessetsu
dut Regulator allow custom_model
dut Amplifier forbid opamp
dut Amplifier only resistor, capacitor, transistor, diode
```

`only` makes component kinds an allowlist; the non-component kinds keep their defaults unless allowed. Policy kinds are the component keywords plus `custom_model`, `initial` and `nonphysical_value`.

| Code | Meaning |
|---|---|
| `KES-B001` | Bench or composition error: no `dut` line, malformed policy, DUT module missing from the design, defined by the bench, never instantiated, or missing a port the bench connects |
| `KES-B002` | DUT policy violation, naming the component and instance |
| `KES-B003` | `--bench-sha256` is malformed or does not match |
| `KES-B004` | Informational: design top-level statements ignored |

Diagnostics are attributed to their file with `[bench]` or `[design]` prefixes and that file's line numbers. JSON reports the bench under `requirements` with `schema_version: "kessetsu.bench.v1"`, the bench SHA-256, `design_sha256`, `dut_modules`, the assertion count and `hash_pinned`. `--bench` cannot be combined with `--requirements`. External model files referenced by either file resolve relative to the design file.

`--measure EXPR` (repeatable; MCP `measure`) evaluates extra metric expressions after the run and reports them under `measurements` without grading them; a failing expression is a `KES-S003` warning. When the run includes an operating point and no extra measurements were requested, node voltages and branch currents are listed automatically.

`--report report.md` writes a Markdown performance report after evaluation: the design and requirement identities (SHA-256), simulator and Kessetsu versions, a table of every check with its limit, simulated value and status plus an empty hand-calculation column, the device models used with their provenance, and a scope note. It follows the same overwrite rule as other outputs (`--force`) and appears in JSON `artifacts` as `test_report`. MCP `kessetsu_test` accepts `report_path` and `overwrite`.

Each assertion receives a deterministic `KES-Txxx` code in source order. Results are separated into `PASS`, `FAIL`, `ERROR`, and `SKIPPED`: an unmet threshold is `FAIL`; a missing measurement is `ERROR`; and an incomplete simulation produces `SKIPPED`. Unsupported metric names and invalid argument shapes are semantic `KES-C006` errors and never reach the simulator. If any non-passing assertion state exists, the command returns exit code `4`.

Supported primitive metrics are `value`, `min`, `max`, `peak`, `average`/`avg`, and `rms`. `peak` means `max(abs(x))`, not the signed maximum. In OP analysis, `value`, `min`, `max`, and `average` return the signed scalar value, while `peak` and `rms` return its magnitude. Equality and inclusive comparators use defined absolute/relative tolerances for small numeric differences; strict `<` and `>` boundaries are not relaxed.

Positive current enters the component's canonical positive/reference pin. This is the `plus` pin for a voltage source, so the measured current of a source delivering power is often negative. Human output displays engineering prefixes together with physical units. JSON contains the same typed assertion report and numeric summary.

When required, set `KESSETSU_NGSPICE` to an explicit simulator executable path. If that path cannot be launched, simulation fails closed with exit code `3`.

### `render`

Produces SVG, PNG, or a single-page vector PDF from canonical Schematic IR. The output extension selects the format. PNG scale is limited to `0.25..8`, and background can be `white|transparent`.

```bash
kess render circuit.kess --output circuit.svg
kess render circuit.kess --output circuit.png --scale 3 --background transparent
kess render circuit.kess --output circuit.pdf
```

### `export`

Produces machine-readable or editable artifacts through the shared versioned exporter contract:

```bash
kess export circuit.kess --target schematic-json --output circuit.kessetsu.json
kess export circuit.kess --target spice --output circuit.spice
kess export circuit.kess --target kicad --output circuit.kicad_sch
kess export circuit.kess --target ltspice --output circuit.asc
kess export circuit.kess --target bom-csv --output circuit.bom.csv
kess export circuit.kess --target handoff-json --output circuit.handoff.json
```

`bom-csv` groups physical selections and keeps unresolved rows explicit. `handoff-json` records
part/footprint readiness and exact external model dependencies without embedding prohibited model
bodies. `render` and connectivity-preserving exports stop without creating output and emit a
`KES-X...` diagnostic when canonical connectivity is not verified or when the target cannot safely
represent a required feature. Replacing an existing file requires `--force`. With `--format json`,
artifacts report schema/version, MIME type, SHA-256, byte length, connectivity, capability,
warnings, and known losses. See the [export matrix](exports.md) for format boundaries.

### `share`

Compiles and validates `.kess` source or a supported SPICE netlist (`--input auto|kess|spice`, file path or `-` stdin) and encodes a self-contained Web Hub share link (`https://kessetsu.com/#kessetsu=1.<base64url-gzip>`):

```bash
kess share examples/rc_low_pass.kess --name "1 kHz RC Low-Pass"
kess share filter.cir --format json
kess share - --name "Divider" --format json < divider.kess
```

In `human` or `text` mode, `kess share` prints the share URL (followed by any advisory warnings on stderr, such as external local model files that are not embedded in URLs or URLs exceeding 8,192 characters). With `--format json`, it returns the `kessetsu.share_link.v1` report (`schema_version`, `url`, `fragment`, optional `name`, `source_bytes`, `encoded_chars`, `local_models_required`, and `warnings`) inside the `kessetsu.cli.v1` envelope.

### `mcp`

Starts a stdio Model Context Protocol (MCP) server exposing Kessetsu's verification, simulation, schematic, calculation, study, share-link, and export tools (`kessetsu_guide`, `kessetsu_capabilities`, `kessetsu_check`, `kessetsu_simulate`, `kessetsu_test`, `kessetsu_render_schematic`, `kessetsu_export`, `kessetsu_import_spice`, `kessetsu_tool`, `kessetsu_study_plan`, `kessetsu_study_run`, `kessetsu_share_link`) and the `design_circuit` prompt:

```bash
kess mcp
```

Every MCP tool re-invokes `kess` with `--format json` and returns the canonical `kessetsu.cli.v1` envelope as `structuredContent`, so MCP and CLI results are identical.

### `study package`

Creates a new portable research folder from the original study specification and a completed,
checksum-valid result:

```bash
kess study package experiment.kessstudy.json \
  --results experiment-results.json \
  --output publication-package \
  --signal "V(OUT)"
```

The folder contains the exact specification/source, full result JSON, summary and numeric CSV,
labeled SVG, HTML report, dependency/file hash manifest and rerun instructions. Permitted model
resources are retained at their relative paths; prohibited resources are never embedded and
remain exact path/hash/license/source requirements. The output directory must be new and is
published only after all files are written. See
[portable research packages](../guides/portable-research-packages.md).

## JSON Contract

JSON stdout is exactly one JSON object for every invocation. Progress and simulator logs are never written to stdout. The default agent envelope is `kessetsu.cli.v1`. Kessetsu 1.6.0 compile reports use `kessetsu.compile.v9`, canonical schematics use `kessetsu.schematic.v3`, model manifests/locks use `kessetsu.models.v3`/`kessetsu.lock.v3`, simulation results use `kessetsu.simulation.v1`, engineering measurements use `kessetsu.measurement.v3`, assertion reports use `kessetsu.assertion.v1`, provided part-stress reports use `kessetsu.part-stress.v1`, external requirement sets use `kessetsu.requirements.v1`, finite fitting uses `kessetsu.fit.v1` plus `kessetsu.fit-result.v1`, portable folders use `kessetsu.research-package.v1`, capability discovery uses `kessetsu.capabilities.v1`, calculator outputs use `kessetsu.tool.v1`, and share links use `kessetsu.share_link.v1` (encoding `kessetsu.share.v1` URL payloads). Version 1.2.0 used compile v5/schematic v2/model v2/lock v2/measurement v2; 1.1.0 used compile v4/measurement v1. Active subcontracts appear in `domain_versions`. Resolved parameter/field provenance (`kessetsu.parameters.v1`) is opt-in through `--include ir`, not additional default JSON bulk.

See the [engineering-measurement contract](measurements.md) for assertion primitives, derived-metric formulas, analysis requirements, and sign conventions.

Default output is intentionally compact. In addition to command/schema metadata, it contains only `status`, diagnostics, summary, measurements, assertions, an optional `part_stress` report when ratings exist, and artifact references. Canonical AST/IR/graph/SPICE, analysis datasets, the complete typed simulation, model manifest/lock content, and raw logs appear under `debug` only when selected through the corresponding `--include` option.

Successful `check` summary:

```json
{
  "schema_version": "kessetsu.cli.v1",
  "command": "check",
  "status": "success",
  "domain_versions": {
    "compile": "kessetsu.compile.v9",
    "simulation": null,
    "measurement": null,
    "assertion": null,
    "requirements": null,
    "export": null
  },
  "diagnostics": [],
  "summary": {
    "errors": 0,
    "warnings": 0,
    "info": 0,
    "analyses": 0,
    "measurements": 0,
    "assertions": null
  },
  "measurements": {},
  "assertions": null,
  "requirements": null,
  "artifacts": []
}
```

Examples that request debug fields:

```bash
kess compile circuit.kess --format json --include ast,ir,graph,spice
kess simulate circuit.kess --format json --include datasets,raw-log --force
kess simulate circuit.kess --format json --include simulation --force
kess compile circuit.kess --format json --include models --force
```

The first command adds `debug.ast`, `debug.ir`, `debug.graph`, and `debug.spice_netlist`; the second adds `debug.datasets` and `debug.raw_log`; the third adds the complete `debug.simulation`; and the fourth adds `debug.models.manifest` and `debug.models.lock`. Unselected large fields are omitted entirely rather than serialized as `null`.

The assertion field of a `test` result is independently versioned and summarized:

```json
{
  "schema_version": "kessetsu.assertion.v1",
  "assertions": [
    {
      "code": "KES-T001",
      "status": "PASS",
      "metric": "peak",
      "signal": "I(V1)",
      "actual": 0.005,
      "threshold": 0.1,
      "unit": "A"
    }
  ],
  "summary": {
    "total": 1,
    "passed": 1,
    "failed": 0,
    "errors": 0,
    "skipped": 0
  }
}
```

Diagnostic fields are shared across every stage:

```json
{
  "code": "KES-E003",
  "severity": "error",
  "stage": "erc",
  "message": "Floating Pin: R1.p1 is not connected to anything.",
  "component": "R1",
  "pin": "p1"
}
```

A successful `compile` reports the written SPICE file as a `spice_netlist` entry in `artifacts`. If a model or subcircuit is used, the deterministic model lock beside it (`amp.kessetsu.lock` for `amp.spice`) is also reported as a `model_lock` artifact. Netlist text appears only with `--include spice`; model provenance and lock content appear only with `--include models`. On I/O or runtime failure, `status` is never `success`.

Kessetsu checks both SPICE and model-lock destinations before writing either. Each SPICE
artifact has its own lock, so several designs can share a folder. An identical existing lock
is reused without rewriting, and a design's own Kessetsu lock is updated when its models
change. A lock path holding anything other than a Kessetsu lock requires `--force`. Even with
`--force`, the lock destination cannot be the source. Before 1.7.1 every file used one shared
`kessetsu.lock` per folder; an old one is left untouched.

## Model and Subcircuit Use

User-defined device models and op-amp subcircuits are typed declarations, not raw SPICE:

```kessetsu
model diode SafeD version=1.0.0 license=MIT Is=2e-9 Rs=0.5
model bjt SafeN npn version=1.0.0 license=MIT Is=1e-12 Bf=100
model mosfet SafeP pmos version=1.0.0 license=MIT Vto=-2 Kp=4
subcircuit opamp SafeOp (in_p,in_n,vcc,vee,out) version=1.0.0 license=MIT gain=100k bandwidth=2MHz
external_subcircuit opamp OPA197 (in_p,in_n,vcc,vee,out) file="models/OPAx197.LIB" entry=OPAx197 sha256=<64-hex-digest> version="Final 1.3" license="vendor terms" source="vendor URL" simulator=ngspice_ps redistribution=prohibited
```

Exact packaged-model selection:

```kessetsu
model_include kessetsu_analog 1.0.0
opamp U1 KESSETSU_PACKAGE_OPAMP
```

`version` and `license` are required on user declarations; `source` is optional for generated typed models. Allowed parameters are restricted by kind. External declarations require every shown field, resolve `file` relative to a file-based `.kess` source, and verify its exact bytes and catalog-terminal `.SUBCKT` entry before IR. `ngspice_ps` is a closed compatibility value, not arbitrary simulator arguments. Native stdin has no external-byte binding and fails with `KES-C015`; no generic fallback occurs. Web accepts explicit local file selection for the portable profile.  `comparator`/`two_terminal` declarations instantiate with `device`; see the [model catalog](model-catalog.md). SPICE/LTspice output using the relative dependency must stay beside the source. Unknown parameters, incorrect polarity/kind, invalid pin order, duplicate names, resource/hash failures, or raw-directive payloads produce structured `KES-C010..017` diagnostics. Built-in generic verification paths remain available but are never substituted for a requested external model.

## Exit Codes

- `0`: Success.
- `1`: Flattening, semantic-validation, or ERC failure.
- `2`: Parse, I/O, safe-output-policy, or export/render frontend failure.
- `3`: Simulator launch, process, or runtime failure.
- `4`: One or more assertions did not pass.

Human and JSON formats use the same code path and exit semantics.

## Agent Loop

Agents can connect through `kess mcp` (see the [agent design workflow](../guides/agent-workflow.md)) or invoke the CLI directly by reading JSON fields only:

1. Run `capabilities --format json` (or MCP `kessetsu_guide` / `kessetsu_capabilities`) once to inspect the installed build instead of assuming features from a website or prompt.
2. Run `check - --format json` (accepting `.kess` or SPICE via `--input auto`) to obtain syntax, semantic, and ERC diagnostics.
3. Run `compile - --format json --include spice` when inspection of the canonical netlist is needed.
4. Run `simulate - --format json` to read typed measurements and the analysis summary.
5. Run `test - --requirements frozen.kessreq --format json` when the supervising process, rather than the design source, owns acceptance criteria. Optionally pin `--requirements-sha256`; record `requirements.sha256` from the response.
6. Read `assertions.assertions[].status`, `actual`, `threshold`, and summary fields to determine the remaining target difference.
7. Revise only the design source (`.kess` or SPICE) and repeat the same call, then render the schematic (`render`) and export handoff artifacts (`export`). Sizing and studies can be driven via `kessetsu_tool` (`tool`), `kessetsu_study_plan` (`study plan`), and `kessetsu_study_run` (`study run`).

The repository contract suite verifies this flow with a cross-platform fixture: it reads the measured 200 mA result from a failing 10 Ω candidate, revises the resistor to 100 Ω, and passes the assertion at 20 mA. The test never parses human terminal text.
