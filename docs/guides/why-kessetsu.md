# Why Kessetsu?

Kessetsu connects jobs that are often separate: describe a circuit, validate topology before
simulation, run real Ngspice, check engineering requirements against an independent bench or
requirement contract, draw a connectivity-verified schematic, and export editable EDA artifacts.
It uses Ngspice for simulation, not a replacement physics engine.

## Without Kessetsu vs. With Kessetsu

| Task | Typical ad-hoc workflow | With Kessetsu |
| :--- | :--- | :--- |
| **Checking an AI-suggested circuit** | Copy netlist by hand, run simulator manually, eyeball waveforms, or trust unverified prose | Evaluator owns supplies, loads, DUT policy, and limits in a `--bench` file (or `.kessreq`); AI iterates via `kess mcp` or `kess test`, getting real Ngspice `PASS / FAIL` measurements |
| **Turning a netlist into a schematic** | Redraw the circuit manually in a desktop schematic editor | Automatic, connectivity-verified schematic generated from `.kess` or imported SPICE, ready for SVG, PNG, PDF, KiCad, or LTspice |
| **Catching wiring & bias mistakes early** | Debug cryptic convergence errors or silent pseudo-transient ramp artifacts | Structural Electrical Rules Check (ERC) catches floating pins, shorted sources, nets without a DC path to ground (`KES-E010`), and voltage-defined/inductor loops (`KES-E011`) before Ngspice starts |
| **Starting nominal calculations** | Re-enter equations on scratch paper, then transcribe into a simulator | Shared analytical [circuit calculators](https://kessetsu.com/tools/) (`voltage-divider`, `rc-lowpass`, `non-inverting-opamp`, `zener-regulator`) generate editable `.kess` ready for simulation |
| **Sharing a reproducible design** | Screenshots and disconnected files | Single readable `.kess` or SPICE source that runs identically in the browser Web Hub, AI agent loop, and terminal CLI |

## What it adds to a SPICE workflow

- A compact circuit language with units, named parameters, and reusable modules—alongside direct support for existing Ngspice netlists (`--input auto|spice`).
- Structural ERC before simulation, translating Ngspice messages back to source names.
- Human-owned test benches (`--bench`) with `dut` policies, assertion-only `.kessreq` contracts, executable measurements, and Markdown `--report` tables with an empty hand-calculation column.
- Automatic schematics and nine visual, structured, and editable engineering export formats,
  including BOM CSV and physical-part handoff JSON.
- The same circuit semantics in a zero-upload browser workspace, four browser/CLI [circuit calculators](https://kessetsu.com/tools/), a local CLI, and a stdio MCP server (`kess mcp`).

You can use Ngspice directly when its broader netlist language is what you need. Kessetsu
is useful when you want the complete edit → check → simulate → draw → handoff loop in one workflow.
It does not promise every SPICE construct, better electrical results, or faster execution.

## Use your own AI agent

An agent writes `.kess` (or a `.SUBCKT` SPICE netlist), invokes `kess mcp` or `kess test --bench bench.kess --format json`, reads the
diagnostics and measured failures, then revises the design. No Kessetsu AI subscription
is needed. Keep supplies, loads, DUT policies, and acceptance limits in a human-owned `--bench` file (or `.kessreq`) so the agent cannot change its own grading harness.
See the [four-stage amplifier benchmark](../../examples/assignment-amplifier/README.md),
[agent design workflow](agent-workflow.md), and
[agent cookbook](cookbook.md#give-an-external-agent-a-complete-task).

## Keep working in your preferred EDA tool

KiCad and LTspice remain full graphical design environments. Kessetsu produces editable
schematics so you can continue there; source-level assertions and model dependencies do
not automatically become native EDA features. Review the [export reference](../reference/exports.md).

## Know what a result means

A passing assertion establishes a result for the supplied model and simulation conditions,
not a physical hardware guarantee. Generic and datasheet-anchored models can omit important
device effects. The [component reference](../reference/supported-domain.md) and
[model catalog](../reference/model-catalog.md) explain those boundaries.

Start with the [tutorial](tutorial.md), [Web editor](web-editor.md),
[circuit calculators](https://kessetsu.com/tools/), or
[CLI installation](https://kessetsu.com/install/).
