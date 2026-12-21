# Agent design workflow

This guide is for AI agents (and the people supervising them) that use Kessetsu to design,
check, and hand off analog circuits. It is served verbatim by the `kessetsu_guide` MCP tool,
so an agent connected through `kess mcp` receives the same rules a human reads here.

The promise: when a person says **"use Kessetsu"**, the agent should produce a design that
is traceable, testable, and reviewable without the person writing a long prompt about
Ngspice, output parsing, or file organization.

## Connecting your AI agent (`kess mcp`)

After installing the CLI (`kess --version`), register Kessetsu's built-in stdio MCP server:

- **Claude Code:**
  ```bash
  claude mcp add -s user kessetsu -- kess mcp
  ```
- **Claude Desktop, Cursor, Windsurf, or any `mcpServers` client:**
  ```json
  {
    "mcpServers": {
      "kessetsu": {
        "command": "kess",
        "args": ["mcp"]
      }
    }
  }
  ```
  *macOS GUI note:* GUI apps such as Claude Desktop, Cursor, and Windsurf often do not inherit shell `PATH` edits from `~/.zshrc`. If `"command": "kess"` is not found, run `which kess` in Terminal and set `"command"` to the full path (typically `~/.local/bin/kess` expanded to your absolute home directory path).
- **VS Code (`.vscode/mcp.json`):**
  ```json
  {
    "servers": {
      "kessetsu": {
        "type": "stdio",
        "command": "kess",
        "args": ["mcp"]
      }
    }
  }
  ```

Agents with terminal access can also call `kess` directly (`kess check`, `kess simulate`, `kess test`, `kess tool`, `kess study`, `kess render`, `kess share`, `kess export` with `--format json`). The MCP server exposes native tools for every phase:
- `kessetsu_guide`: Returns this workflow guide and engineering constraints.
- `kessetsu_capabilities`: Introspects installed CLI capabilities, built-in models (`language.builtin_models`), supported metrics, commands, and limits.
- `kessetsu_check`: Runs fast static ERC (floating pins, shorts, DC-path checks, voltage-defined loops, naming) and semantic validation without launching a simulator.
- `kessetsu_simulate`: Runs Ngspice simulation (OP, TRAN, AC, DC), evaluates optional `measure` expressions (`measure: ["rms(V(OUT))", ...]`), and returns dataset vectors and measurements (automatically populating OP node voltages and branch currents when no explicit measurements are requested).
- `kessetsu_test`: Evaluates circuit performance against either a human-owned test bench (`bench` / `bench_path` / `bench_sha256` with `dut` policies) or a human-locked `.kessreq` requirement contract (`requirements` / `requirements_path` / `requirements_sha256`, automatically stripping inline `assert` lines when external requirements are supplied). Supports optional ungraded inspection probes (`measure: [...]`) and Markdown performance report generation (`report_path`, `overwrite`).
- `kessetsu_render_schematic`: Renders a connectivity-verified schematic as PNG (default), SVG, or PDF (via `output_path` ending in `.png`, `.svg`, or `.pdf`) for visual inspection.
- `kessetsu_export`: Exports circuits to `kicad`, `ltspice`, `bom-csv`, `spice`, `schematic-json`, or `handoff-json` (use `kessetsu_render_schematic` for `png`, `svg`, or `pdf`).
- `kessetsu_import_spice`: Converts supported SPICE netlists into editable, reviewable `.kess` source and returns the full `kessetsu.spice-import.v1` report (`kess_source`, `names`, `summary`, `diagnostics`).
- `kessetsu_tool`: Nominal engineering calculators (`divider` for resistive dividers under load, `rc_lowpass` / `rc-lowpass` for first-order filters, `non_inverting_opamp` / `non-inverting-opamp` for non-inverting op-amp stages, and `zener_regulator` / `zener-regulator` for 3.3 V / 5.1 V / 12 V Zener shunt regulators) with exact, E12, or E24 standard component selection, returning editable `.kess` source and a clickable `share_url`.
- `kessetsu_study_plan`: Plans deterministic multi-condition parameter studies (parameter sweeps, tolerance corners, temperature grids, seeded Monte Carlo draws) without side effects.
- `kessetsu_study_run`: Executes multi-condition parameter studies sequentially, evaluating assertions across all cases to verify yield, corners, and feasible design points.
- `kessetsu_share_link`: Generates a self-contained, clickable `https://kessetsu.com/#kessetsu=1...` Web Hub URL (`kessetsu.share_link.v1`) from `.kess` or SPICE source so the user can open, inspect, and simulate the circuit in one click.

## The disciplined loop

1. **Requirements or bench first.** Turn the request into measurable limits *before* choosing a
   topology. Prefer a human-owned bench (`bench.kess` with `dut <Module>`) when supplies,
   stimulus, load, and allowed device kinds must stay fixed; otherwise write assertion-only
   `requirements.kessreq`. Never weaken a limit to make a design pass; if a limit looks
   impossible, report it to the human.
2. **Design in readable source.** Write `design.kess` with named nets for every signal that
   matters (`IN`, `OUT`, `VCC`...), a comment stating the target, and modules for repeated
   blocks. Initial component values can be sized using `kessetsu_tool` (voltage dividers,
   RC low-pass filters, non-inverting op-amp stages, and Zener shunt regulators with exact,
   E12, or E24 series). SPICE netlists are accepted too (see below), but `.kess` is the reviewable format.
3. **Check structure.** Call `kessetsu_check`. Fix every ERC error (floating pins, shorted
   sources, missing DC path to ground, voltage-defined loops, ambiguous ground) before
   simulating; these are the root cause of most cryptic simulator failures.
4. **Test against the bench or requirements.** Call `kessetsu_test` with the design and the
   unchanged `bench_path` / `bench` or `requirements_path` / `requirements` (on the CLI,
   `kess test design.kess` refreshes the `design.spice` it generated earlier; `--force` is only
   needed to replace an explicit artifact or a file Kessetsu did not write). Pass `measure`
   (CLI `--measure`) to inspect ungraded internal nodes or bias currents, and `report_path`
   (CLI `--report report.md`) to write a Markdown performance table. Iterate on the design only.
   Each assertion returns PASS/FAIL/ERROR/SKIPPED with its measured value. For parameter
   variations, corner analysis, or Monte Carlo distributions, call `kessetsu_study_plan` and
   `kessetsu_study_run`.
5. **Show the human.** Call `kessetsu_render_schematic` and save `schematic.svg` (or `.png` /
   `.pdf`) next to the design. A person can review a schematic; nobody reviews a netlist.
6. **Hand off and share.** Export what the next step needs (`kicad`, `ltspice`, `bom-csv`,
   `spice`, `schematic-json`, `handoff-json`) and call `kessetsu_share_link` (or `kess share`)
   to generate a self-contained `https://kessetsu.com/#kessetsu=1...` Web Hub link.
7. **Report honestly.** Summarize: requirements, final PASS table (or `--report` table),
   clickable Web Hub share link, assumptions (ideal sources, generic or datasheet-anchored
   models, no tolerances unless studied), and open risks.

Recommended project layout:

```text
my-circuit/
  bench.kess             # or requirements.kessreq, owned by the human/evaluator
  design.kess            # the circuit, edited by the agent
  report.md              # optional Markdown performance report (--report)
  schematic.svg          # rendered for review
  design.kicad_sch       # optional handoff
  NOTES.md               # decisions, assumptions, final PASS table
```

## Kessetsu source in one screen

```kessetsu
// Target: 1 kHz RC low-pass, unity passband gain.
net GND
net IN
net OUT

source VIN ac(1V)            // also: 5V, sine(0V,1V,1kHz), sine_ac(0V,1V,1kHz,1V), pulse(...), pwl(...)
resistor R1 1k
capacitor C1 159nF

connect VIN.plus, R1.p1 to IN
connect R1.p2, C1.p1 to OUT
connect VIN.minus, C1.p2 to GND

simulate ac dec 40 10Hz 100kHz   // also: op | tran 10us 5ms | dc VIN 0V 5V 100mV
```

- Components and pins: `resistor|capacitor|inductor` (`p1`,`p2`),
  `diode D1 1N4148` (`p1`,`p2` or aliases `anode`/`a`, `cathode`/`k`; built-ins include `1N4148`, `1N4007`, `1N5819`, `LED_RED`, `LED_GREEN`, `LED_BLUE`, `LED_WHITE`, `1N4733A`, `BZX84C3V3`, `BZX84C5V1`, `BZX84C12`),
  `transistor Q1 npn 2N3904` (`c`,`b`,`e`; built-ins include `2N3904`, `2N3906`, `2N2222`, `BC547`, `BC557`, `BC337`, `BD139`, `BD140`, `TIP31C`, `TIP32C`),
  `jfet J1 2N5457` (`d`,`g`,`s`; built-ins `2N5457`, `J201`, `2N5460`),
  `mosfet M1 IRF540` (`d`,`g`,`s`, optional `b`; built-ins include `IRF540`, `IRF9540`, `2N7000`, `BSS84`),
  `switch S1 [model]` (`p1`,`p2`,`ctrl_p`,`ctrl_n`),
  `opamp U1 [KESSETSU_OPAMP_V1|KESSETSU_OPAMP_V2|LM358|TL072]` (`in_p`,`in_n`,`vcc`,`vee`,`out`),
  `vcvs E1 2.0` / `vccs G1 10mS` / `ccvs H1 1k` / `cccs F1 50.0` (`p_out`,`n_out`,`ctrl_p`,`ctrl_n`),
  `source` / `current_source` (`plus`,`minus`; a `current_source` drives its current out of `minus` into the circuit and back into `plus`, as in SPICE).
- `net GND` is always SPICE node `0`. Name every net you will measure.
- Initial conditions: `initial V(OUT) = 2.5V` (or `{v_init}`, emits SPICE `.ic` before `.control`).
- Parameters: `param fc: Hz = 1kHz`, then `capacitor C1 {1 / (2 * pi * 1k * fc)}`.
- Reusable blocks: `module LowPass(input,output,gnd) { ... }` and `use LowPass F1(fc=2kHz)`.
- Custom device models: `model diode D1 version=1.0.0 license=MIT Is=2n Rs=0.5 N=1.75`.

The [language reference](../reference/language.md) is authoritative. `kess capabilities --format json`
(MCP `kessetsu_capabilities`) lists every built-in model under `language.builtin_models` with its
component keyword, polarity, provenance, and exact `.model` card, so you can read `BF`, `IS`, or `IKF`
before biasing a stage.

## Requirements (`.kessreq`)

One assertion per line, literal limits only:

```text
// Owned by the evaluator; the design agent must not edit this file.
assert upper_cutoff(V(OUT),V(IN)) > 950Hz
assert upper_cutoff(V(OUT),V(IN)) < 1050Hz
assert gain_at(V(OUT),V(IN),100Hz) > 0.99
```

Common metrics: `value|min|max|peak|pk2pk|p2p|vpp|average|avg|rms(V(net))`, `gain(out,in)`,
`gain_at(out,in,f)`, `upper_cutoff/lower_cutoff(out,in[,ref_f])`, `phase(out,in,f)`,
`impedance(V(node[,ref]),I(source),f)`,
`supply_power(V(supply),I(source)[,V(supply2),I(source2)][,start,stop])`,
`frequency/freq(V(net)[,start,stop])`, `period(V(net)[,start,stop])`,
`duty_cycle/duty(V(net)[,start,stop])`, `output_power(V(out),RL[,start,stop])`, `efficiency(...)`,
`thd(signal,f[,start,stop[,hann]])`, `rise_time/fall_time/settling_time/overshoot(...)`, `dissipation(device[,start,stop])`.
Signals: `V(net)`, `V(net1,net2)` (differential across OP/TRAN/DC/AC), `V(device)`, `V(component.pin,net)`, `I(device)`, `P(device)`. The
[measurement reference](../reference/measurements.md) defines exact semantics and the
analysis each metric needs (for example cutoff and `impedance` metrics need `simulate ac`).

## Benches: the evaluator owns the whole test

A `.kessreq` fixes the limits, but the design still chooses its own supplies, input, load, and
analysis window, so a design could pass by changing the test instead of the circuit. When that
matters, the human writes a bench: an ordinary `.kess` circuit with the sources, load, analyses,
and assertions, plus a `dut <Module>` line. The agent's file only supplies that module.

```bash
kess test design.kess --bench bench.kess --format json
kess test design.kess --bench bench.kess --report report.md
```

Over MCP, pass `bench` (text) or `bench_path` (and optional `bench_sha256`, `measure`,
`report_path`) to `kessetsu_test` together with the design source.
Inside the module, ideal sources, ideal controlled sources, models the design declares itself,
precharged internal nodes, and non-positive passives are rejected (`KES-B002`) unless the bench
allows them. Read the bench to learn the required ports; a missing port fails with `KES-B001`
and lists the module's interface. Checks only grade the bench's assertions; to see inside your
module, pass `measure` (CLI `--measure`), for example `value(I(U1_RE1))`, or rely on the automatic
operating-point listing when the bench runs `simulate op` (module-local names carry the instance
prefix, such as `U1_`). Extra measurements are reported, never graded.

For a complete real-world example—including a discrete-only `dut` policy, eleven checks, a
reference design, and passing agent designs—see the
[four-stage amplifier example](../../examples/assignment-amplifier/README.md) and the
[CLI reference](../reference/cli.md#human-owned-benches---bench).

## Using SPICE you already have

Every circuit command accepts a supported Ngspice-style netlist directly. Kessetsu converts
it through the canonical importer, then applies the same ERC, simulation, assertions,
schematic, and exports. Five-terminal op-amps (`XU1 in_p in_n vcc vee out` with
`KESSETSU_OPAMP_V1`, `KESSETSU_OPAMP_V2`, `LM358`, `TL072`, or `OPAMP`) become native `opamp`
components, numeric SPICE nodes can be referenced directly in `.kessreq` (`V(1)`, `V(2)`),
inline `.model` cards for D/NPN/PNP/NJF/PJF/NMOS/PMOS/VDMOS/SW are imported as typed models,
and root-level `.ic V(node)=value` directives convert natively to `initial V(NODE) = value`;
`.control` blocks and output/node-set directives (`.print`, `.plot`, `.meas`, `.nodeset`,
`.options`...) are skipped with warnings because Kessetsu owns measurement. Unsupported
constructs fail with line numbers instead of being dropped. See the
[SPICE import guide](spice-import.md).

## Reading results

- Top-level `status`: `"success"` means compilation, simulation, and all assertions passed (exit code `0`). When any requirement fails, `kess test` / `kessetsu_test` reports `status: "test_failed"` (exit code `4`); compile/ERC errors report `"compile_failed"` (exit code `1` or `2`), and simulator failures report `"simulation_failed"` (exit code `3`).
- Assertion outcomes live in `assertions.assertions[*]`, where each entry carries `code`, `expression`, `status` (`"PASS" | "FAIL" | "ERROR" | "SKIPPED"`), `actual`, `expected`, and `unit` (aggregate counts are in `summary.assertions`).
- Diagnostics carry stable codes: `KES-P*` parse, `KES-C*` semantic, `KES-E*` ERC, `KES-B*` bench/DUT policy, `KES-L*` schematic connectivity/layout, `KES-S*` simulator, `KES-T*` assertions, `KES-N*` SPICE input. Fix the first error first.
- `KES-S004` (convergence/timestep) usually means a floating node, an ideal source loop,
  a missing DC path to ground, or an unrealistic step. Re-run `kessetsu_check` and add
  realistic source/load resistance before touching simulator options.

## Honest limits

Simulation evidence is not hardware validation. Built-in models are generic or clean-room
datasheet-anchored approximations, and built-in op-amp macromodels draw zero supply-rail
current. Passing assertions prove only the stated conditions under the selected models and
analyses. Say so in the final report.
