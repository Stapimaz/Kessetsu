# Kessetsu Architecture Constitution

This document defines the core algorithms, compilation pipeline, and language-design standards of Kessetsu. **Every developer and AI agent working on the project must follow these rules before changing code.**

> **For product behavior:** see [documentation](README.md) and the [changelog](../CHANGELOG.md). Local execution planning follows `AGENTS.md`.

## 1. Core System Components

Kessetsu consists of two primary parts:

1. **`kessetsu-core` (Rust):** Contains the language parser, AST construction, Circuit IR conversion, ERC (Electrical Rules Check) engine, SPICE netlist generator, and automatic schematic-layout engine.
   - It builds as a library (`lib`), a CLI (`bin/`), and WebAssembly for the Web (`wasm.rs`).
2. **`webapp` (React/TypeScript):** The UI where users write source and inspect results such as schematics and plots. It runs `kessetsu-core` in the browser through WASM.

### Compilation Pipeline

```text
Kessetsu Source (.kess)
    │
    ▼
  Parser (kessetsu.pest → pest → AST)
    │
    ▼
  Module Flattening → Canonical AST
    │
    ▼
  Circuit IR (typed conversion + semantic validation)
    │
    ▼
  Canonical Graph → ERC
    │
    ├──► SPICE Netlist
    ├──► Schematic IR → Render / EDA Export
    └──► CompileReport (CLI/WASM/API)
```

**Critical rule:** Every backend—SPICE, layout, ERC, and JSON—must consume Circuit IR. No backend may generate output directly from the AST.

### Single Compile Contract

The canonical Core entry points are `compile_source(source, options) -> CompileReport` and its resource-aware form `compile_source_with_resources(source, options, resources) -> CompileReport`. Neither writes files, launches processes, or prints logs; frontends bind resource bytes and own those side effects. Current reports are versioned as `kessetsu.compile.v9` and, depending on options, can carry the flattened AST, typed IR, deterministic graph summary, SPICE, canonical `kessetsu.schematic.v3`, SVG, temporary legacy layout, and KiCad output. External resource bytes never appear in the report.

Parse, flattening, semantic, and ERC failures are normalized into the shared `Diagnostic` model. If any error-severity diagnostic exists, no backend output is produced. Warnings and informational diagnostics may accompany successful output. The CLI and WASM layers must remain adapters around this entry point and must not construct parallel compilation pipelines.

The CLI renders the canonical report inside the `kessetsu.cli.v1` agent envelope without changing Core semantics. Default JSON contains only compact status, diagnostic, summary, measurement, assertion, and artifact fields. AST, IR, graph, SPICE, datasets, and raw simulator logs are serialized only through explicit `--include` options. Compile, simulation, measurement, and assertion contract versions are declared in `domain_versions`. An unknown CLI schema request is rejected with `KES-F002` before compilation or file output begins. JSON stdout remains exactly one object. File output is a frontend responsibility: an existing destination is not overwritten without `--force`, and generated output may never overwrite the source `.kess` file.

`capabilities.rs` owns the side-effect-free `kessetsu.capabilities.v1` discovery manifest used
by `kess capabilities`. It assembles live schema constants, the shared export catalog and the
measurement evaluator's supported-name catalog, plus explicit command/output policies and bounded
workload limits. It is an introspection contract, not a second compiler or an executable plugin
surface: it reads no source, launches no simulator and does not bypass Circuit IR.

When the CLI source path is `-`, source is read from stdin. Stdin-based `compile`, `simulate`, and `test` commands do not write a SPICE file unless an explicit `--output` is supplied. The netlist remains in memory for simulation, and JSON callers can request its text through `--include spice`. This removes the need for temporary source files and makes side-effect-free stdin requests byte-stable for the same input and options. Existing safe-overwrite behavior for file-based commands remains unchanged.

Simulator discovery checks packaged executable locations and system fallbacks. Automation and packaging environments may specify an executable through `KESSETSU_NGSPICE`. This override does not change the compilation pipeline, and launch/process failures remain CLI exit code `3`.

## 2. Core Contract Boundaries

### Circuit-tool boundary

`tools::calculate_tool` is a pure shared calculation contract (`kessetsu.tool.v1`) for
nominal engineering tools. Typed SI inputs produce selected component quantities,
analytical results, equations, assumptions and editable `.kess` source. Generated circuits
must cross `compile_source` before any simulation or backend export; tool calculations
never invent assertion PASS results or generate SPICE/drawing artifacts independently.
The CLI and WASM adapters share this contract. Frontends own file writes, downloads and
workspace recovery. Preferred E12/E24 values describe nominal selection, not tolerance analysis.

### SPICE import boundary

`spice_import.rs` owns a pure, bounded `kessetsu.spice-import.v1` conversion contract.
It parses only a declared Ngspice-compatible subset into typed import records, emits editable
`.kess`, and recompiles that source through the canonical compiler before reporting success.
It never sends imported text directly to a backend or simulator. CLI circuit commands (`check`,
`compile`, `simulate`, `test`, `render`, `export`) accept SPICE netlists directly through
`--input auto|spice`, routing them through `import_spice` before canonical compilation; `kess mcp`
exposes the same CLI JSON contracts over stdio via dedicated MCP tools (`kessetsu_guide`,
`kessetsu_capabilities`, `kessetsu_check`, `kessetsu_simulate`, `kessetsu_test`,
`kessetsu_render_schematic`, `kessetsu_export`, `kessetsu_import_spice`, `kessetsu_tool`,
`kessetsu_study_plan`, `kessetsu_study_run`, and `kessetsu_share_link`) without owning separate
circuit semantics.
Source supports literal R/C/L, independent V/I sources, linear dependent sources (VCVS `E`,
VCCS `G`, CCVS `H`, CCCS `F` with 0 V current-sense folding), voltage-controlled switches `S`
with `.model ... SW`, built-in and inline `.model` D/Q/M/SW cards (converting D/NPN/PNP/NMOS/PMOS/SW
parameters into typed `model` declarations, including breakdown parameters `bv`, `ibv`, `nbv`, `ibvl`,
`nbvl`, built-in Zener diodes `1N4733A`, `BZX84C3V3`, `BZX84C5V1`, `BZX84C12`, and warning on
descriptive vendor fields), OP/TRAN/AC/DC analyses and literal `.param` assignments whose single
electrical unit is inferred from supported uses. First-line plain titles, `.control ... .endc`
blocks and output/simulator-option directives (`.print`, `.plot`, `.save`, `.meas`, `.options`)
are skipped with diagnostics (`KES-N010`..`KES-N012`) because Kessetsu owns simulation execution
and measurement evaluation. Unknown electrical directives, arbitrary include paths, expressions
and unsupported device families fail with source-line diagnostics; they are not silently dropped.
Frontends retain the original input bytes, own safe output writes and expose name mappings.
Source-embedded `.SUBCKT` definitions map to source-local modules and root `X` cards map to
module instances, so port identity, local topology and typed literal defaults/overrides survive
instead of being silently flattened. Nested instances, implicit subcircuit globals and body
directives remain fail-closed. Ambiguous/unused parameters and SPICE parameter expressions also
fail closed. External model libraries remain outside automatic conversion: callers must use the
existing contained, exact-hash, typed resource contract because a path alone cannot establish
bytes, pins, license or redistribution policy. Non-linear behavioral sources (`VALUE`, `POLY`,
`TABLE`, `LAPLACE`, `FREQ`, `B`) and schematic-file import remain outside the declared subset
and fail closed.

Dialect compatibility, edge cases, and regression coverage are continuously enforced by the
30-fixture clean-room SPICE compatibility corpus (`core/tests/spice_corpus_contract.rs`).

### Parameter-expression boundary

`expression.rs` parses bounded engineering expressions into typed nodes and resolves
top-level named quantities through a deterministic dependency graph. Numeric component
fields are evaluated into `Quantity` during semantic IR conversion, without textual
substitution or numeric string round-trips. Dimensional arithmetic normalizes percent/angle
scales internally and validates the destination unit. Circuit IR carries optional
`kessetsu.parameters.v1` parameter and field-binding provenance; backends use resolved values
and never evaluate expressions. Empty provenance is omitted for literal circuits.

The parameter contract accepts passive, DC-source and supported waveform expressions in
top-level/module scopes, plus numeric analysis and inline-assertion fields at the root. Typed waveform arguments
and indexed analysis expressions resolve directly to Quantity through the shared numeric
evaluator. Literal and expression waveforms use one constructor/validation path. Component
bindings identify waveform fields; optional sorted analysis bindings carry the zero-based
IR analysis index and numeric field, rather than inventing a component identity.
Inline threshold and supported numeric metric expressions resolve into IR quantities.
Optional indexed numeric assertion arguments are authoritative for measurement evaluation;
the original signal text remains for display/legacy literal compatibility, never numeric
expression evaluation. Sorted assertion bindings record the assertion index and field.
Signal/component names and THD policy remain literal. Independent `.kessreq` files explicitly
reject expressions (including braced constants), retaining literal limits and byte identity.
`elaboration.rs` rebinds names in typed expression trees before shared IR evaluation;
it never substitutes source text or formats resolved numbers back into syntax. Module
defaults remain lexical; explicit overrides bind in the caller's scope before default
dependency resolution. Provenance records structured instance paths and effective overrides.
Declared module ports survive into IR for ERC and remain virtual graph aliases, not
drawable physical pins.
Virtual `ModulePort` parameters also preserve their structured instance path, including
literal modules without quantity provenance. Definition names identify source-embedded
modules within the document; no external circuit-module package resolution is implied.
Parameterized module analyses/assertions are explicitly rejected until their target/context
handling is implemented; place these at the root. Globals are
not implicitly captured. Existing literal module IDs and deterministic graph naming remain unchanged.
Recursion/expansion guards protect flattening. Requirements retain their independent ownership.
Root inputs use the pure `kessetsu.inputs.v1` contract through `compile_source_with_inputs`,
with source, output options and bound resources supplied separately. Existing entry points
delegate with empty inputs. Only declared root names and numeric literals are accepted;
validate discarded default names/dimensions before binding typed expression nodes. Preserve
original/default and effective override provenance. Optional `effective_source` materializes
only accepted root declaration expression spans for ordinary save/share/recompile workflows;
compilation never evaluates that edited string or generates backend output from it. Source
bytes, independent requirements and resource bindings remain caller-owned. Native and WASM
share this contract; no persistent Web override UI or hidden save/share state is introduced.
Elaboration carries internal parameter-origin metadata separately from the serialized AST/IR:
declaration and effective override positions survive nested flattening, while default
provenance stays unchanged. Structured parameter errors use these positions, not text-search
guesses. Other diagnostics still retain the existing fallback source annotation.
Source parsing is size/statement bounded before typed AST construction; waveform grammar is
non-recursive. Shared statement expression-node accounting covers all numeric roles during
parsing/expansion, with bounded numeric conversion afterward. Work ceilings are per pass,
not a claimed exact aggregate instruction count; see the language reference for limits.
The Web explicitly accepts earlier v4–v8 source-share envelopes when compiling with v9, recompiles source
normally and still checks exact packages. Unknown/future schema versions are not generalized
into an acceptance range. New shares identify the active compile schema.

### Bench boundary

`bench.rs` owns the pure `kessetsu.bench.v1` composition of a human-owned bench with an
externally authored design. The bench is ordinary `.kess` source plus top-level
`dut <Module> [allow|forbid|only kinds]` lines, which are extracted before parsing (the core
grammar is unchanged). Composition parses both files, takes only the design's module, model,
subcircuit, external-subcircuit and package declarations as complete parser-validated spans,
ignores the design's top-level statements and checks the port contract. The composed source then
crosses the normal `compile_source` pipeline; nothing bypasses Circuit IR. DUT policies are
enforced on the compiled IR using each component's module `instance_path` and model provenance,
so nested modules are covered. Diagnostics are remapped to bench/design line numbers. Native CLI
and MCP own file reads and hash pinning; Core never reads files. Hashes identify inputs for review
and CI; they are not a tamper-proofing mechanism against a party who can write both files.

## 3. Workflow and Adapter Boundaries

### Agent-proposal boundary

The Web adapter owns a provider-neutral review workflow around two frontend contracts:
`kessetsu.agent-task.v1` carries human-owned requirements, the exact current source and its SHA-256;
`kessetsu.agent-proposal.v1` carries only the matching base hash, complete proposed source and a
bounded untrusted summary. These envelopes are transport records, not Circuit IR and not Core
verification results. They never bypass parsing, elaboration, Circuit IR or normal backends.

Import keeps the candidate separate from editor state. The browser validates schema/size/base
identity, renders a bounded line diff, compiles with the same in-memory model bindings and runs the
candidate through a separate cancellable browser simulator. Acceptance is an explicit frontend
state transition only after a completed run; it retains one exact prior-source snapshot for undo.
Reject, close, stale-base failure, compile failure, simulation failure and cancellation do not
mutate the document. Proposal text cannot create PASS status. This static-site transport performs
no network request and stores no provider credential. Future hosted/BYOK/local-agent transports
must produce the same proposal contract and may not weaken review, Core verification or acceptance.

### Research-data boundary

`research_data.rs` owns pure versioned CSV preview/import, explicit quantity/calibration
mapping, retained raw evidence and scalar comparison. Research data is not fabricated
`SimulationResult` data. Native/WASM adapters own local reads/writes and later Web interaction;
origins are caller declarations, never attestations. Comparison retains coverage/window
exclusions and full residual arrays; it does not extrapolate, silently align, fit a model or
change circuit requirements. Validation reconstructs normalized data from original CSV and
mapping. See the [research-data guide](guides/research-data.md) for implemented scope/bounds.
The Web adapter exposes this boundary as a local-only modal workflow: the user previews two
CSV files, explicitly confirms mappings, compares normalized datasets and downloads the full
evidence object. It does not mutate or persist the open circuit and does not upload data.
A successful typed transient, AC or DC simulation can also be projected through Core into the
same validated dataset shape. The projection records simulation hash, solver, analysis and
vector mapping; AC is explicitly linear magnitude rather than a silent complex/phase coercion.

### Python/notebook boundary

The optional Python package is a local adapter over the versioned CLI and artifact contracts.
It launches `kess` with an argument vector rather than a shell, checks exact schema names and
turns simulation, experiment and research-data records into dependency-free typed tables or
optional pandas DataFrames. It does not parse `.kess`, generate SPICE, evaluate measurements,
interpolate data or calculate residuals. Simulation projection and comparison continue through
Core-owned CLI commands. Notebook code runs in the user's Python environment; no Python runtime
is embedded in Web Core and no circuit/model data is uploaded by the adapter.

### Finite fitting boundary

`fitting.rs` consumes checksum-validated completed experiment results and validated
`ResearchData`; it never launches a simulator or parses source independently. Fit parameters
must be explicit study axes with typed bounds. Observation selectors bind a candidate to one
revision, temperature and optional non-fit condition. Core projects the retained simulation
through `research_data.rs`, preserves the complete comparison and scores declared calibration
observations using weighted RMS residual/uncertainty. Holdout validation is reported separately
and cannot influence selection. Failed candidates, masks, boundary hits and near-equivalent
candidates remain evidence in `kessetsu.fit-result.v1`. The result claims only the best eligible
point on the finite evaluated grid: no continuous/global optimum, physical mechanism,
identifiability or extrapolation is inferred. CLI and Python are adapters over this contract;
the Web editor does not carry a placeholder fitting UI or include the unused fitting module in
its current WASM bundle.

### Local experiment boundary

`experiment.rs` owns pure `kessetsu.experiment.v1` validation, deterministic case generation,
identity, shared measurements/constraints and finite feasible candidate selection. Cases
use canonical root `CompileInputs` and Circuit IR, not AST-generated backends or textual
expression substitution. Exact independent requirements replace IR assertions before
regeneration from IR. Native/browser adapters own sequential scheduling, cancellation,
binding, checkpoints and downloads. Explicit temperature config applies to IR-generated
decks; conflicting local control/temperature overrides fail closed. Seeded draws belong
to Core, not frontend RNGs. Full evidence is independent of plot decimation. Resume binds
plans/provenance/requirements and runtime fingerprints; checksums detect accidental
corruption, not independent attestation. Explicit-window dynamic metrics belong to measurement contract v3.
See the [study guide](guides/parameter-studies.md).

## 4. Language Syntax and Rules

### Supported Components

| Keyword | Type | Pins | SPICE Prefix |
|---|---|---|---|
| `resistor` | Passive | p1, p2 | R_ |
| `capacitor` | Passive | p1, p2 | C_ |
| `inductor` | Passive | p1, p2 | L_ |
| `couple` | Mutual inductor coupling | L1, L2 (inductor refs) | K_ |
| `diode` | Semiconductor | p1, p2 | D_ |
| `transistor` | BJT (NPN/PNP) | c, b, e | Q_ |
| `jfet` | JFET (NJF/PJF) | d, g, s | J_ |
| `mosfet` | MOSFET (NMOS/PMOS) | d, g, s (optional b) | M_ |
| `switch` | Voltage-controlled switch | p1, p2, ctrl_p, ctrl_n | S_ |
| `opamp` | Operational amplifier | in_p, in_n, vcc, vee, out | X_ |
| `vcvs` | Voltage-controlled voltage source | p_out, n_out, ctrl_p, ctrl_n | E_ |
| `vccs` | Voltage-controlled current source | p_out, n_out, ctrl_p, ctrl_n | G_ |
| `ccvs` | Current-controlled voltage source | p_out, n_out, ctrl_p, ctrl_n | H_ (with V_SENSE_) |
| `cccs` | Current-controlled current source | p_out, n_out, ctrl_p, ctrl_n | F_ (with V_SENSE_) |
| `device` | Catalog-backed external comparator/two-terminal | Model family pins | X |
| `source` | Voltage source | plus, minus | V_ |
| `current_source` | Current source | plus, minus | I_ |

### Fundamental Rules

- `source` is the canonical component type for DC and waveform voltage sources; generated SPICE uses the `V_` prefix.
- `switch` represents a voltage-controlled switch with conduction pins `p1`, `p2` and control terminals `ctrl_p`, `ctrl_n`, defaulted to `KESSETSU_SW_V1` or configured with a typed `model switch`.
- `jfet <id> <model>` represents an N-channel or P-channel JFET (`d`, `g`, `s`), defaulted to built-in `2N5457` (NJF) or configured with `2N5460` (PJF) or a typed `model jfet <name> njf|pjf`.
- `mosfet` connects drain, gate, and source (`d`, `g`, `s`), with an optional 4-terminal bulk connection (`b: <net>` / `connect <id>.b to <net>`) defaulting to source `s` when omitted.
- `couple <id> <L1> <L2> <k>` defines mutual magnetic coupling between inductors (`0 < k <= 1`), supporting two-winding and uniform multi-winding statements.
- Linear dependent sources:
  - `vcvs <id> <gain>`: voltage-controlled voltage source (SPICE `E`), with dimensionless gain `ratio` (`SIUnit::Ratio`).
  - `vccs <id> <gm>`: voltage-controlled current source (SPICE `G`), with transconductance in Siemens `S` (`SIUnit::Siemens`, also accepting `siemens` or `mho`).
  - `ccvs <id> <rm>`: current-controlled voltage source (SPICE `H`), with transresistance in `Ohm` (`SIUnit::Ohm`); generates an internal 0 V sense branch `V_SENSE_<id>` across control pins.
  - `cccs <id> <gain>`: current-controlled current source (SPICE `F`), with dimensionless gain `ratio` (`SIUnit::Ratio`); generates an internal 0 V sense branch `V_SENSE_<id>` across control pins.
- **Values:** Component values are parsed into typed quantities. SI prefixes are supported:
  - `resistor R1 10k` → 10000 Ω
  - `capacitor C1 100uF` → 100 µF
  - `source Vin 5V` → 5 V DC
  - `source Vin sine(0V, 1V, 1kHz)` → transient sine source
  - `source Vin ac(1V)` → small-signal AC source
  - `source Vin sine_ac(0V, 1V, 1kHz, 1V)` → shared transient and AC source
  - Backward compatibility: `source Vin "SINE(0 1V 1kHz)"` is also accepted as a string.
- **Simulation commands:** Analysis commands are not carried as raw SPICE strings. They become typed `Analysis` variants during semantic conversion. Unsupported commands, invalid arity, incompatible units, or an invalid sweep direction fail closed with `KES-C009`.
  - `simulate op` — DC operating point
  - `simulate tran 10us 1ms` — transient analysis
  - `simulate tran 100ps 10ns uic` — model initial-condition transient, no DC operating point
  - `simulate ac dec 10 1Hz 1MHz` — AC analysis
  - `simulate dc V1 0V 5V 100mV` — independent voltage/current-source sweep
- **Assertions:**
  - `assert max(V(out)) < 3.3V`
  - `assert peak(I(D1)) < 100mA`
  - `assert output_power(V(out),RL) > 2W`
  - The canonical definitions of primitive and derived metrics, analysis requirements, and sign semantics are in `docs/reference/measurements.md`.

## 5. Circuit IR (Intermediate Representation)

A typed intermediate layer exists between the AST and SPICE/layout/ERC. Its purposes are:

1. **Type safety:** Typed parameters such as resistance, capacitance, and waveform replace `value: String`.
2. **Static validation:** Electrical constraints can be checked before SPICE runs.
3. **Backend independence:** Syntax can evolve without forcing backend semantics to change.
4. **Agent access:** AI agents may inspect typed IR and diagnostics from compile reports; raw IR is not accepted as backend input.

**Rule:** No backend may bypass IR and operate directly on the AST.

## 6. Node-Naming Algorithm (`graph.rs`)

Component pin names, canonical backend order, SPICE prefixes, and layout pin coordinates are defined once in `core/src/component.rs`. Graph, ERC, SPICE, and layout must not define independent pin lists. A physically disconnected pin is represented by `Option<NetId>::None`, never by a magic integer. `NetId(0)` is the typed ground identity.

SPICE nodes are not assigned arbitrary integers. Kessetsu uses the following readability and determinism rules:

1. Everything connected to an explicit `net GND` is always node `"0"`, and this explicit reference takes precedence over the legacy fallback. If no explicit GND exists, the lexicographically first voltage-source `minus` net is used for backward compatibility. When multiple independent candidates exist, Kessetsu still selects deterministically but also emits `KES-E008`; ambiguity is never silently accepted.
2. **User-named nets are first-class identities.** If the user declares `net output`, that net appears as `output` in SPICE.
   - A component and a net may not share the same exact identifier (`KES-E006`).
   - A physical net may not have multiple user names (`KES-E007`).
3. For unnamed nets, the connected pin names are sorted alphabetically and the first pin name is selected.
4. Dots in the pin name become underscores and the result receives an `N_` prefix.
   - *Example:* If a node connects `R1.p2`, `C1.p1`, and `Q1.b`, the first alphabetically is `C1.p1`, so the node becomes **`N_C1_p1`**. SPICE refers to its voltage as `v(N_C1_p1)`.

**Determinism rule:** The same canonical graph must always produce the same node names. This algorithm must not be broken. User-named nets take precedence; automatic naming is only a fallback for unnamed nets.

**Note:** The algorithm is deterministic but not edit-stable. Adding a component can change an automatically generated name. Important measurement points should use user-named nets.

## 7. SPICE Engine and Standard Models

Ngspice integration uses a repository/release sidecar on Windows and the `KESSETSU_NGSPICE` override in automation and other packaging environments.

- Known parts such as `2N3904`, `1N4148`, and `IRF540` cause the SPICE generator to append the appropriate built-in `.model` definition automatically. Users do not need to write `.model` directives.
- **Model provenance:** IR records whether each model is built in or user-defined and records its type.
- **Model quality:** Built-in models are generic. Manufacturer-specific models and additional quality levels belong to later releases.
- **Canonical numbers:** Generated SPICE uses one formatter. Mid-range values are trimmed decimal values, very small and large values use normalized lowercase exponents, and neither `-0` nor binary floating-point artifacts may leak into output.

### Supported Models

| Model | Type | Source |
|---|---|---|
| 2N3904 | BJT NPN | Built in |
| 2N3906 | BJT PNP | Built in |
| 2N2222 | BJT NPN | Built in |
| BC547 | BJT NPN | Built in |
| BC557 | BJT PNP | Built in |
| BC337 | BJT NPN (800 mA) | Datasheet-anchored built in |
| BD139 | BJT NPN (1.5 A, 80 V) | Datasheet-anchored built in |
| BD140 | BJT PNP (1.5 A, 80 V) | Datasheet-anchored built in |
| TIP31C | BJT NPN (3 A, 100 V) | Datasheet-anchored built in |
| TIP32C | BJT PNP (3 A, 100 V) | Datasheet-anchored built in |
| KESSETSU_POWER_NPN_V1 | Generic power BJT NPN | Verified built in |
| KESSETSU_POWER_PNP_V1 | Generic power BJT PNP | Verified built in |
| 1N4148 | Diode | Built in |
| 1N4007 | Diode | Built in |
| 1N5819 | Schottky diode | Built in |
| LED_RED | Red indicator LED diode | Built in |
| LED_GREEN | Green indicator LED diode | Built in |
| LED_BLUE | Blue indicator LED diode | Built in |
| LED_WHITE | White indicator LED diode | Built in |
| 1N4733A | Zener diode (5.1 V breakdown) | Built in |
| BZX84C3V3 | Zener diode (3.3 V breakdown) | Built in |
| BZX84C5V1 | Zener diode (5.1 V breakdown) | Built in |
| BZX84C12 | Zener diode (12 V breakdown) | Built in |
| 2N5457 | JFET (NJF; also aliased as `J2N5457`) | Built in |
| J201 | JFET (NJF) | Built in |
| 2N5460 | JFET (PJF) | Built in |
| IRF540 | MOSFET NMOS | Built in |
| IRF9540 | MOSFET PMOS (VDMOS) | Built in |
| 2N7000 | MOSFET NMOS | Built in |
| BSS84 | MOSFET PMOS | Built in |
| KESSETSU_PMOS_V1 | Generic MOSFET PMOS | Verified built in |
| KESSETSU_SW_V1 | Generic voltage-controlled switch | Verified built in |
| KESSETSU_OPAMP_V1 | Generic op-amp subcircuit (rail-clamped) | Verified built in |
| KESSETSU_OPAMP_V2 | Physical op-amp subcircuit (rail headroom, slew, rout) | Verified built in |
| LM358 | Op-amp subcircuit (asymmetric rail headroom, GBW=1MHz, SR=0.5V/us) | Built in |
| TL072 | Op-amp subcircuit (JFET-input, symmetric headroom, GBW=3MHz, SR=13V/us) | Built in |

Default built-ins are `2N3904`/`2N3906` for BJTs, `2N5457` (with alias `J2N5457`) for JFETs, `IRF540` for MOSFETs, `1N4148` for diodes, `KESSETSU_SW_V1` for switches, and `KESSETSU_OPAMP_V1` for op-amps. Built-in Zener breakdown diodes (`1N4733A`, `BZX84C3V3`, `BZX84C5V1`, `BZX84C12`), Schottky (`1N5819`), and indicator LEDs (`LED_RED`, `LED_GREEN`, `LED_BLUE`, `LED_WHITE`) provide characterized breakdown and forward behavior. Built-in generic JFET models (`2N5457`/`J2N5457`, `J201`, and `2N5460`) provide characterized pinch-off and transconductance behavior, alongside 36 distinct built-in models (37 model names including `J2N5457`). `1N4148`/`1N4007` carry provenance version `1.0.1`; this does not establish manufacturer fidelity or enforce device ratings. Exact packaged models are unchanged. `KESSETSU_*` models are Kessetsu's own open-licensed generic verification models; they are not claimed to match a specific manufacturer's data sheet. `KESSETSU_PMOS_V1` has provenance version `1.0.1` and uses portable Ngspice `MOS1` parameters. `KESSETSU_SW_V1` has provenance version `1.0.0` and implements a voltage-controlled switch with `vt=0.5 vh=0 ron=1 roff=1Meg`. `KESSETSU_OPAMP_V1` has provenance version `1.1.0` and connects to `vcc` and `vee` to enforce anti-windup supply-rail output clamping (with safe symmetric clamping when `V(vcc) <= V(vee)`). `KESSETSU_OPAMP_V2` has provenance version `1.0.0` and models `gain=200k`, `bandwidth=1MHz`, 1 V rail headroom, 0.5 V/µs slew rate (`500k` V/s), and 50 Ω linear output resistance.

### Typed User-Model and Subcircuit Boundary

Kessetsu does not accept raw `.include`, `.model`, `.subckt`, or control directives. Users provide typed declarations only. Parameter allowlists, numeric values, model kind/polarity, and metadata are validated during semantic conversion before Core produces a canonical directive:

```kessetsu
model diode SafeD version=1.0.0 license=MIT Is=2e-9 Rs=0.5 bv=10 ibv=1m
model switch FastSW version=1.0.0 license=MIT vt=1.0 vh=0.1 ron=0.1 roff=10Meg
model mosfet SafeP pmos version=1.0.0 license=MIT Vto=-2 Kp=4
model jfet CustomJ njf version=1.0.0 license=MIT vto=-2 beta=1.2m
subcircuit opamp SafeOp (in_p,in_n,vcc,vee,out) version=1.0.0 license=MIT gain=100k bandwidth=2MHz rail_headroom=1 slew_rate=500k rout=50
```

- Device model kinds are `diode`, `bjt`, `mosfet`, `jfet`, and `switch`. The safe subcircuit template is currently limited to `opamp`.
- BJTs require `npn|pnp`; MOSFETs require `nmos|pmos`; JFETs require explicit polarity `njf` or `pjf` and accept the Level-1 Shichman-Hodges parameter allowlist (`vto`, `beta`, `lambda`, `rd`, `rs`, `cgs`, `cgd`, `pb`, `is`, `fc`, `b`, `kf`, `af`, `tnom`). Switches accept `vt`, `vh`, `ron`, and `roff` parameters. Diodes accept standard junction parameters plus breakdown parameters `bv`, `ibv`, `nbv`, `ibvl`, and `nbvl`. Component/model kind or polarity mismatch produces `KES-C004`.
- User models and subcircuits carry required `version` and `license` metadata; `source` is optional. Electrical parameters come from a fixed allowlist for each kind. Unknown, duplicate, or non-finite parameters produce `KES-C010`.
- Op-amp subcircuits require positive `gain` and `bandwidth`. Optional physical macromodel parameters include `rail_headroom` (non-negative, default `0.0`), `slew_rate` (positive, e.g. `500k` for 0.5 V/µs), and `rout` (positive linear output resistance in ohms). Invalid values produce `KES-C012`.
- Op-amp pin order must match the shared component catalog byte for byte: `in_p,in_n,vcc,vee,out`. A mismatch is `KES-C012`. Backends do not own separate pin lists.
- Built-in, packaged, user-model, and subcircuit names share one case-insensitive namespace. Collisions produce `KES-C013`.
- Simulator capability is recorded as `ngspice-35+`. Unsupported package or simulator versions fail closed with `KES-C011`.

Exact packages are selected with syntax such as `model_include kessetsu_analog 1.0.0`; floating versions and ranges are not supported. Resolved models and packages appear in a `kessetsu.models.v3` manifest containing source, license, version, simulator capability, a `sha256:` content hash and any typed external parameter interface. When file-based compile/simulate/test uses a model, a deterministic per-artifact lock (`amp.kessetsu.lock` beside `amp.spice`, schema `kessetsu.lock.v3`) is written beside the SPICE artifact and reported as a `model_lock` CLI artifact. Stdin-only calls do not write files; callers can request manifest and lock content through `--include models`.

External subcircuits use the typed `external_subcircuit` contract in the [model catalog](reference/model-catalog.md). The declaration carries a source-relative resource reference, exact SHA-256, `.SUBCKT` entry, canonical pin mapping, provenance, closed simulator-compatibility mode, and explicit redistribution policy. It may additionally expose a bounded `instance_parameters="Name:Unit,..."` allowlist, but every exposed name must already exist in the exact library header. Instance literals/expressions are unit-checked, resolved into Circuit IR and emitted by backends without mutating model text. The native CLI resolves only files contained under the `.kess` source directory; Core validates bytes before producing IR. Simulation stages an exact temporary copy and maps `ngspice_ps` only to the bounded Ngspice compatibility option. Op-amp, comparator and two-terminal families use the shared catalog. Web supports explicit in-memory local bindings and a bounded portable analog library profile. Only ephemeral browser simulation decks receive exact validated text through IR-selected references; ordinary SPICE/compile/IR/lock/export data retains dependencies, not resource bodies. Native-only compatibility fails before browser execution. No implicit upload, persistence or model substitution is permitted.

The [external-device contract](reference/model-catalog.md) extends
external subcircuits through closed catalog-backed interface families and explicit local
resource bindings. Its implementation/acceptance status is tracked separately; an accepted
ADR alone does not establish device, browser-model or export support. All new devices must
cross typed IR and use the shared catalog's pins/roles/geometry, never op-amp substitution.

Attempts to hide `.control`, `.include`, shell syntax, or line breaks inside quoted parameters cannot cross typed numeric and metadata validation. When an error exists, the SPICE backend does not run. Regression tests protect this injection boundary.

### Physical-part boundary

`part` statements attach optional manufacturer, MPN, footprint, complete logical-pin-to-pad map,
user note and condition-qualified provided peak-voltage/peak-current/average-dissipation limits to
a declared electrical component. Elaboration qualifies assignments inside modules; semantic
conversion validates identities, typed positive limits, mandatory per-limit conditions and catalog
pins, then stores them separately in `kessetsu.physical-parts.v2`. Unknown fields, duplicate
assignments, missing targets, malformed limits, partial or ambiguous pin maps and assignments to
virtual module ports fail closed as `KES-C024`.

The electrical component kind, value, simulation model and graph connectivity are unchanged. SPICE
generation does not consume physical-part metadata. Missing fields remain absent, and a footprint
without a pin map does not imply one. After simulation, `stress.rs` evaluates available model stress
against supplied limits in `kessetsu.part-stress.v1`; this advisory report remains separate from
design/evaluator assertions and cannot establish datasheet compliance, SOA, thermal safety or
manufacturability. The additive IR field advances the compile report contract to
`kessetsu.compile.v9`.

## 8. ERC (Electrical Rules Check), Simulation and Assertions

> **Note:** Older versions used the term DRC. The correct term for schematic-level checks is **ERC (Electrical Rules Check)**. DRC refers to physical PCB design checks.

### Structural Checks Without Simulation

| Code | Severity | Description |
|---|---|---|
| KES-E001 | Error | Duplicate component declaration |
| KES-E002 | Error | Undefined component reference |
| KES-E003 | Error | Floating mandatory pin |
| KES-E004 | Error | Direct short circuit (`source plus == minus`) |
| KES-E005 | Error | Pin reference not present on the component type |
| KES-E006 | Error | Component/net namespace collision |
| KES-E007 | Error | Multiple user names for one physical net |
| KES-E008 | Error | Multiple independent ground candidates |
| KES-E009 | Error | Duplicate net declaration |
| KES-E010 | Error/Warning | Net group without any DC path to ground |
| KES-E011 | Error/Warning | Loop of voltage-defined branches (voltage sources, inductors, controlled-source outputs, current-sense branches) or a shorted inductor |
| KES-E012 | Warning | Dangling net touching only one component pin |
| KES-E013 | Error | Duplicate initial condition for a net |
| KES-E014 | Error | Initial condition on an undeclared or unconnected net |
| KES-E015 | Error | Initial condition on ground or with a non-finite voltage |
| KES-E016 | Warning | Resistor, capacitor or inductor with a non-positive value |

Structural checks (`KES-E010`..`KES-E012`) run only when no other ERC error exists. Their DC
model is fixed per component kind: resistors, diodes, switch conduction paths, inductors and
voltage-defined branches conduct; capacitors, current sources, MOSFET gates and controlled-source
inputs do not; op-amp and external-device pins are opaque and assumed to provide their own
reference; an `initial` condition references its net. Ngspice may "solve" such topologies through
its pseudo-transient fallback, but the result is a ramp artifact, not a DC solution. Findings are
errors when an analysis reports DC values (OP, DC sweep, transient without `uic`) or when AC
linearizes nonlinear devices around that undefined bias; linear AC-only and `uic` transient
circuits receive warnings.

### Runtime Diagnostics

| Code | Severity | Description |
|---|---|---|
| KES-S001 | Error | Simulator executable could not be launched |
| KES-S002 | Error | Simulator process/output failure |
| KES-S003 | Warning | Simulator warning or runtime cleanup warning |
| KES-S004 | Error | Convergence, singular-matrix, or timestep failure |
| KES-S005 | Error | Fatal or aborted simulator output |
| KES-S006 | Error | Measurement or analysis-dataset parse failure |

Assertion results are separate from simulation diagnostics and use the versioned `kessetsu.assertion.v1` report. Every assertion receives a deterministic `KES-T001`, `KES-T002`, and so on in source order, with one of `PASS`, `FAIL`, `ERROR`, or `SKIPPED`. Missing measurements never become `NaN`; they produce an explanatory `ERROR`. Unsupported metric names and invalid argument shapes fail semantic compilation before simulation. If simulation does not finish successfully, Kessetsu does not fabricate assertion results and reports them as `SKIPPED`. An empty assertion report is never successful: `kess test` emits `KES-T000` before simulator discovery, while `kess simulate` remains valid without assertions.

Evaluator-owned requirements use the assertion-only `kessetsu.requirements.v1` contract in the [CLI reference](reference/cli.md#evaluator-owned-requirements). Core parses exact `.kessreq` bytes, enforces the same typed assertion semantics, and returns their SHA-256 identity. Native CLI attaches the resulting assertions to the already compiled `CircuitIR` before simulation; measurement and assertion backends consume that IR and never parse the external file directly. Inline and external assertions cannot be mixed. Optional expected-hash pinning fails closed before simulation. This records and separates requirement ownership but does not replace caller-controlled filesystem permissions.

### Simulation Domain and Runner Boundary

Native simulator-process details do not leak into the shared Core simulation contract. A versioned `SimulationRequest` contains typed analyses, netlist, timeout, and artifact policy. `SimulationResult` keeps analysis, simulator/process status, measurements, warnings, errors, raw logs, and artifact references separate. Native Ngspice and future browser adapters implement the same `SimulationRunner` boundary.

The native runner creates a unique temporary directory for every run. Successful artifacts are cleaned up; failure artifacts are retained only under an explicit `retain_on_failure` policy. The runner discovers and probes the simulator executable, terminates it on timeout, and accepts a shared cancellation token. CLI `simulate` and `test` both use this runner.

Ngspice analysis data is not scraped from stdout tables. Generated SPICE writes deterministic `wrdata` artifacts after every typed analysis. OP becomes a sorted scalar map, transient and DC become a shared axis plus real signal series, and AC becomes a frequency axis plus real/imaginary signal series. The parser normalizes exponents, decimal commas, and LF/CRLF differences. Malformed, duplicate, or non-finite data fails closed with `KES-S006`.

### Assertion and Measurement Semantics

The current measurement contract is `kessetsu.measurement.v3`. AC-only `gain_at`,
`lower_cutoff` and `upper_cutoff` consume the
first typed AC dataset, interpolate magnitude along log frequency without extrapolation,
and select cutoff bands using an explicit reference or an unambiguous sampled peak.
Missing edges and disjoint automatic bands fail closed. Legacy metric semantics and
the assertion/requirements envelopes remain unchanged. See the
[measurement contract](reference/measurements.md) for exact boundary rules.

- `value` selects the final sample; `min` and `max` select signed extrema; `average` (`avg`) is the arithmetic mean; `rms` is root mean square.
- `peak` is the absolute peak, `max(abs(x))`, not the positive maximum. Generated `.meas` fallback measures positive maximum and negative minimum separately, then selects the larger magnitude.
- OP contains one scalar sample. For OP, `value`, `min`, `max`, and `average` return the same signed value; `peak` and `rms` return its magnitude.
- Equality and inclusive limits (`==`, `<=`, `>=`) use default tolerances of `abs=1e-9` and `rel=1e-6`. Strict `<` and `>` are never relaxed by tolerance.
- Current direction follows the Ngspice branch-current convention: positive current enters the component's canonical positive/reference pin. This is `plus` for a voltage source and `p1` for an inductor. A voltage source delivering power therefore often has negative OP current. The assertion engine removes sign only for explicitly magnitude-based metrics such as `peak` and `rms`.
- Because AC data is complex, raw `min`, `max`, `peak`, `average`, and `rms` reductions currently fail closed with `ERROR`. Frequency-domain magnitude and phase metrics are defined in the engineering-measurement layer.

### Output Formats

- **Human mode (default):** stage/code/message diagnostics on stderr; assertion PASS/FAIL lines may use terminal color.
- **JSON mode (`--format json`):** machine-readable structured diagnostics.

  ```json
  {
    "code": "KES-E003",
    "severity": "error",
    "stage": "erc",
    "message": "Floating Pin: R1.p1 is not connected to anything.",
    "component": "R1",
    "pin": "p1",
    "field": null,
    "line": null,
    "column": null
  }
  ```

**Important:** ERC reports detected risks. It does not replace physical validation or engineering review. Thermal behavior, PCB parasitics, ESD, and manufacturer tolerances remain outside ERC scope.

## 9. Schematic Ownership and Layout Engine

Circuit IR is the single source of electrical semantics; the versioned Schematic IR is the single source of drawing semantics. Schematic IR is generated from Circuit IR and the canonical graph. It explicitly carries component instances, canonical pin anchors, orientation, wire endpoints and segments, junctions, disconnected crossings, net labels, bounds, and quality/connectivity reports. For the same Circuit IR, serialization must be collection/declaration-order independent and byte-stable.

Render/export ownership follows this boundary:

```text
Circuit IR + Canonical Graph
        → kessetsu.schematic.v3
        → SVG / PNG / PDF / Schematic JSON / KiCad / LTspice exporters
        → CLI artifact writer or Web download UI
```

Renderers and exporters never return to the AST or legacy layout shapes. They do not redefine component pins, connections, or symbol geometry. The shared symbol/pin catalog lives in `core/src/component.rs`. The Web displays Schematic IR/SVG and adds interactions such as zoom, pan, component/net inspection and reusable-block navigation. Physical Circuit IR components retain structured module ancestry for this presentation purpose; SPICE identifiers and simulation topology remain flattened and canonical. File writes, overwrite policy, and browser downloads remain outside pure Core exporter results.

`layout.rs` remains only as a legacy characterization baseline (the temporary legacy layout report field); the canonical engine is `schematic.rs`. History and canonical rules:

Schematic placement originally used a **chain-based vertical-layout** approach for assigning component x/y coordinates. DFS was one heuristic for traversal and initial ordering.

- **Legacy heuristic:** Voltage-source rails, GND direction, through pins, and `is_signal_pin` affect chain order and rotation. Active devices such as BJTs and MOSFETs have separate placement behavior, but ideal orientation is not guaranteed for every topology.
- **Canonical gate:** `kessetsu.schematic.v3` represents every connected graph pin with either a typed wire endpoint or a semantic net label and preserves model provenance and resolved instance parameters without model bodies. Missing or extra pins/nets fail closed with `KES-L001`. Kessetsu also proves coordinate continuity, semantic-label joins and isolated transverse crossings. Foreign-net pin/junction/endpoint contacts, overlapping segments and disconnected islands fail the schematic gate; declared endpoint tags alone are insufficient. SPICE-only compilation remains independent of drawing generation.
- **Placement and routing:** Deterministic layered placement, shared pin-side metadata, orthogonal cost-based routing, and semantic labels for high-fan-out/power nets are canonical. Symbol/wire/label collisions, crossings, and bend counts appear in the versioned quality report.
- **Visual regression:** Deterministic SVG SHA-256 goldens for the schematic corpus are protected by Rust tests, and real-browser rendering is protected by the Playwright corpus.

The schematic engine legalizes symbol/rail space and reserves nearby annotation
blocks when wire-first annotation cannot fit. Shared visible symbol extents account for
off-axis strokes. LTspice adaptation matches semantic pins to native rotation/mirror transforms,
reroutes in actual native pin coordinates and repeats the geometry proof. KiCad preserves
shared annotation positions and uses canonical embedded pin geometry.

## 10. Frontend and Distribution Boundaries

The native CLI and browser workspace are adapters over the same pure Core. Native adapters
own files, subprocesses and simulator discovery; browser adapters own explicit local file
selection, worker scheduling and downloads. Neither reimplements circuit semantics.

Native releases cover Windows x86-64, Linux x86-64 and macOS Intel/Apple Silicon. Windows
packages the version-probed Ngspice sidecar; other targets discover a supported system
installation or an explicit executable override.

The Web lazily loads Core for circuit work and Ngspice on simulation. Ordinary documentation
and changelog routes are static pages, not editor sessions. Sharing carries source and exact
package identities through a bounded URL fragment; local resource bodies and datasets are
not uploaded or embedded. Unknown schemas and package mismatches fail closed.

Use the [CLI reference](reference/cli.md), [Web editor guide](guides/web-editor.md) and
[model catalog](reference/model-catalog.md) for public adapter behavior. Source contributions
must preserve these boundaries and the compatibility rules in [AGENTS.md](../AGENTS.md).
