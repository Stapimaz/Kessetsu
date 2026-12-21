# Kessetsu Documentation

Simulate analog and mixed-mode circuits with real Ngspice, run structural Electrical Rules Checks (catching floating pins, nets without a DC path to ground, and voltage-defined loops before Ngspice starts), check engineering requirements against human-owned test benches (`--bench`) or `.kessreq` contracts, and generate connectivity-verified schematics from standard SPICE netlists or readable `.kess` circuits.

You can use Kessetsu in three ways, all powered by the same deterministic Rust Core:

- **Interactive Web Hub:** Open the [browser workspace](https://kessetsu.com/#editor) or [circuit calculators](https://kessetsu.com/tools/) with zero installation or account.
- **AI Agents via MCP (`kess mcp`):** [Install `kess`](https://kessetsu.com/install/) and register `kess mcp` in Claude Code, Claude Desktop, Cursor, or Windsurf so your AI agent can compile, simulate, test against human-owned `--bench` harnesses or `.kessreq` limits, and render schematics through native tools.
- **Local CLI (`kess test`):** Run structural ERC, human-owned benches (`kess test design.kess --bench bench.kess`), simulations, Markdown performance reports (`--report`), parameter studies, and exports directly from your terminal or CI pipeline.

## Choose where to start

| What brings you here? | Recommended path |
| :--- | :--- |
| **New to Kessetsu?** | Follow the [5-minute first circuit tutorial](guides/tutorial.md) in your browser or start from the [analytical circuit calculators](https://kessetsu.com/tools/)—no installation or account required. |
| **Already have a SPICE netlist (`.cir`, `.sp`)?** | Use [SPICE netlist import and direct use](guides/spice-import.md) to simulate, render a schematic, test under a bench, or convert an existing netlist. |
| **Connecting an AI coding agent (Claude, Cursor, VS Code)?** | [Install `kess`](https://kessetsu.com/install/), read the [Agent design workflow (MCP & CLI)](guides/agent-workflow.md), and inspect the [four-stage amplifier bench example](../examples/assignment-amplifier/README.md). |
| **Looking for syntax, components, or CLI commands?** | Jump to the [Language reference](reference/language.md), [Supported components and limits](reference/supported-domain.md), or [CLI & MCP reference](reference/cli.md). |

## Getting started

- [Tutorial](guides/tutorial.md): build your first circuit, run AC/transient simulation, and check its frequency response.
- [Web Hub guide](guides/web-editor.md): workspace views (`Schematic | Simulation | Split`), interactive `ΔV`/`I`/`P` probing, quick-tweak, SPICE converter, exports, and sharing.
- [Circuit calculators](https://kessetsu.com/tools/): nominal analytical sizing for loaded dividers, RC low-pass filters, non-inverting op-amp stages, and Zener shunt regulators.
- [SPICE netlist import and direct use](guides/spice-import.md): check, test, render, export, or convert supported Ngspice netlists without rewriting them from scratch.
- [Why Kessetsu?](guides/why-kessetsu.md): how structural ERC, human-owned benches, executable requirements, and automatic schematics complement SPICE and desktop EDA tools.

## AI agents and workflows

- [Agent design workflow (MCP & CLI)](guides/agent-workflow.md): connect an AI agent via `kess mcp` or JSON CLI using human-owned `--bench` harnesses, locked `.kessreq` requirement contracts, ERC, simulation, Markdown reports (`--report`), and schematic handoff.
- [Four-stage discrete audio amplifier benchmark](../examples/assignment-amplifier/README.md): end-to-end human-owned `--bench` assignment (`dut` discrete-only policy, 11 checks, reference design, and agent designs).
- [Cookbook](guides/cookbook.md): practical design recipes, reusable module blocks, closed-loop agent tasks, and device models.
- [Parameter studies](guides/parameter-studies.md): multi-condition sweeps across component tolerances, loads, and temperatures.

## Research and data validation

- [Research data](guides/research-data.md): local CSV mapping, residual evidence, and scalar comparisons against simulated traces.
- [Finite parameter fitting](guides/model-fitting.md): calibration-only candidate selection with separate holdout validation.
- [Portable research packages](guides/portable-research-packages.md): bundle exact study evidence, permitted dependencies, and reproducible rerun instructions.
- [Python and Jupyter](guides/python-notebooks.md): inspect simulations, parameter studies, and research evidence in Python.
- [Memristor pulse protocol](guides/memristor-protocol.md): a reproducible threshold-model study with convergence and held-out stimulus checks.

## Reference

- [Language](reference/language.md): `.kess` components, pins, units, parameters, and reusable modules.
- [CLI & MCP](reference/cli.md): commands, human-owned benches (`--bench`), `kess mcp` tool server, overrides, JSON schemas, file safety, and exit codes.
- [Simulation and assertions](reference/simulation-and-assertions.md): OP, DC, AC, and transient analyses with `PASS/FAIL` requirement syntax.
- [Engineering measurements](reference/measurements.md): metric definitions, arguments, and units.
- [Device models](reference/model-catalog.md): built-in generic and datasheet-anchored models, local manufacturer `.lib`/`.mod` bindings, and provenance.
- [Export formats](reference/exports.md): SVG, PNG, PDF, Schematic JSON, SPICE, KiCad, LTspice, BOM CSV, and Handoff JSON.
- [Components and simulation limits](reference/supported-domain.md): what is modeled and what is out of scope.

## Help and updates

- [Troubleshooting](guides/troubleshooting.md): diagnostics, browser storage, Ngspice setup, and installation help.
- [Changelog](../CHANGELOG.md): versioned features, fixes, and migration notes.
- [Report an issue](https://github.com/Stapimaz/Kessetsu/issues): include the version, a minimal reproducible circuit, and the diagnostic, without private model files.
- [Security reporting](../SECURITY.md) and [license](../LICENSE).

Simulation results describe the supplied circuit, models, and conditions; they are not a guarantee of physical hardware performance. Each reference explains relevant assumptions.

For source contributions, read [CONTRIBUTING.md](../CONTRIBUTING.md) and the [architecture rules](architecture.md). Product planning and operational records are maintained separately; this documentation focuses on using and extending the released product.
