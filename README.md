# Kessetsu

[Web Hub](https://kessetsu.com/) · [Install CLI & MCP](https://kessetsu.com/install/) · [Documentation](docs/README.md) · [Agent workflow](docs/guides/agent-workflow.md) · [Amplifier example](examples/assignment-amplifier/) · [Supported domain](docs/reference/supported-domain.md)

**Know whether your circuit meets the spec.** Kessetsu runs a circuit through Ngspice and checks each requirement (gain, bandwidth, output power, distortion, impedance and more) as PASS or FAIL with the measured value. A human-owned **bench** holds the supplies, input, load, analyses and limits; the design under test only supplies a module, so neither a person nor an AI agent can pass by changing the test. Kessetsu also draws a connectivity-checked schematic and exports KiCad, LTspice, SPICE and a BOM. The same Rust core runs as a CLI, in the browser (nothing is uploaded) and as an MCP server for AI agents.

```text
$ kess test claude-opus-5.5.kess --bench ../bench.kess
[PASS] KES-T001 gain_at(V(OUT),V(IN),1kHz) >= 1000 (actual: 1143.8)
[PASS] KES-T003 lower_cutoff(V(OUT),V(IN),1kHz) <= 20 Hz (actual: 4.518 Hz)
[PASS] KES-T004 upper_cutoff(V(OUT),V(IN),1kHz) >= 20 kHz (actual: 697.2 kHz)
[PASS] KES-T005 output_power(V(OUT),RL,10ms,20ms) >= 2 W (actual: 2.897 W)
[PASS] KES-T006 thd(V(OUT),1kHz,10ms,20ms,hann) < 3 % (actual: 0.36 %)
[PASS] KES-T007 supply_power(V(VCC),I(VP),V(VEE),I(VN),10ms,20ms) <= 10 W (actual: 8.382 W)
[PASS] KES-T009 impedance(V(OUT2),I(VT),1kHz) <= 2 Ω (actual: 1.026 Ω)
...
[SUCCESS] All assertions passed.
```

That is a four-stage discrete audio amplifier (±15 V, 8 Ω) that a fresh Claude Opus agent designed through `kess mcp` from the assignment text and bench alone, in under five minutes; a Gemini agent passed with a different topology. Both designs, the bench and a reference design are in [`examples/assignment-amplifier`](examples/assignment-amplifier/).

- **Students:** give your AI agent the assignment and the bench; it designs against real simulation, and you get the circuit, a schematic, an LTspice file and a filled-in performance table (`--report`).
- **Engineers:** keep the SPICE netlists you have (`.SUBCKT` works as the design under test), put supplies, loads and limits in a bench, and run `kess test` locally or in CI.

Before simulating, Kessetsu's electrical rules check rejects circuits Ngspice would "solve" with meaningless numbers, such as a net with no DC path to ground (Ngspice reports 10 mV for 1 mA into an isolated 1 µF) or a loop of voltage sources. A PASS is simulation evidence for the stated models and conditions, not a hardware guarantee.

## Current capabilities

- Human-owned test benches (`kess test design --bench bench.kess`, MCP `bench`/`bench_path`) with `dut` policies that reject ideal sources, design-declared models, precharged nodes and non-positive passives inside the design under test
- Structural ERC before simulation: nets without a DC path to ground, voltage-source/inductor loops, dangling nets, with Ngspice messages translated back to source names
- `impedance` and `supply_power` measurements, datasheet-anchored `BC337`/`BD139`/`BD140`/`TIP31C`/`TIP32C` models, and a Markdown performance report (`--report`)
- Direct `.kess` and supported SPICE netlist (`--input auto|kess|spice`) input across `check`, `compile`, `simulate`, `test`, `render`, and `export`, including 36 built-in semiconductor and op-amp models (37 names including `J2N5457` alias: `1N5819`, `LED_RED/GREEN/BLUE/WHITE`, Zener breakdown diodes, `BC547`/`BC557`, `BC337`, `BD139`/`BD140`, `TIP31C`/`TIP32C`, `2N7000`/`BSS84`/`IRF9540`, `J201`, `LM358`, `TL072`, and more), diode pin aliases (`anode`/`cathode`, `a`/`k`), inline `.model` (`D`/`NPN`/`PNP`/`NMOS`/`PMOS`/`NJF`/`PJF`/`SW`), linear dependent sources (`vcvs`/`vccs`/`ccvs`/`cccs` and SPICE `E`/`G`/`F`/`H`), coupled inductors (`couple` / `K`), 4-terminal MOSFET bulk connections, `.param` math expressions, RKM notation, node `initial` conditions (`.ic`), flexible `pwl` waveforms, and embedded `.SUBCKT` conversion
- Built-in `kess mcp` stdio server exposing 12 MCP tools (`kessetsu_guide`, `kessetsu_capabilities`, `kessetsu_check`, `kessetsu_simulate`, `kessetsu_test`, `kessetsu_render_schematic`, `kessetsu_export`, `kessetsu_import_spice`, `kessetsu_tool`, `kessetsu_study_plan`, `kessetsu_study_run`, and `kessetsu_share_link`) plus the `design_circuit` prompt
- Clickable Web Hub share URLs (`kess share` CLI and `kessetsu_share_link` MCP) and repeatable `kess simulate --measure <EXPR>` simulation queries
- Evaluator-owned, exact-hash `.kessreq` files for agent loops that must not rewrite their own acceptance criteria
- Rust parser, module flattening, and typed Circuit IR (`kessetsu.compile.v9`)
- Unit-checked named parameters, reusable circuit modules and CLI numeric overrides
- Hash-verified local op-amp/comparator/two-terminal models, with explicit browser file selection
- Deterministic net naming and `KES-P/C/E/I/S/F/N` diagnostic namespaces
- SPICE generation, simulator discovery/provenance, and a Windows Ngspice sidecar runtime
- Typed OP/transient/AC/DC simulation results, differential `V(A,B)` probes, `freq`/`period`/`duty_cycle`/`thd`/`pk2pk` measurements, and PASS/FAIL/ERROR/SKIPPED assertion evaluation
- Compact `kessetsu.cli.v1` JSON, stdin-based agent loops, and opt-in debug fields through `--include`
- Versioned `kess capabilities --format json` discovery for commands, contracts, measurements, exports and bounded workloads
- Typed user/package model and subcircuit resolution, provenance manifests, and `kessetsu.lock`
- A canonical, connectivity-verified automatic schematic engine (`kessetsu.schematic.v3`)
- SVG, PNG, PDF, Schematic JSON, SPICE, KiCad, LTspice, BOM CSV, and handoff-manifest exports
- A React Web Hub with WASM Core, zero-click auto-simulate on load, interactive schematic `ΔV`/`I`/`P` probing and `-10%`/`+10%` quick-tweak, and clickable share URLs
- Four shared calculators ([`voltage-divider`](https://kessetsu.com/tools/voltage-divider/), [`rc-lowpass`](https://kessetsu.com/tools/rc-lowpass/), [`non-inverting-opamp`](https://kessetsu.com/tools/non-inverting-opamp/), [`zener-regulator`](https://kessetsu.com/tools/zener-regulator/)), reproducible parameter studies, local research-data comparison, finite calibration/holdout fitting, and an optional Python/Jupyter adapter

Read the [documentation](https://kessetsu.com/docs/) and [changelog](https://kessetsu.com/changelog/) on the website. The [architecture](docs/architecture.md), [component and simulation reference](docs/reference/supported-domain.md), and [measurement reference](docs/reference/measurements.md) define technical behavior and assumptions.

## Web Hub

Kessetsu Web Hub is the primary product surface for people who want to develop circuits directly in a simple, CodePen-like browser workspace. It does not maintain a separate Web-only engine; it runs the same canonical Rust Core as the CLI through WebAssembly.

The current repository build can:

- Edit Kessetsu source in Monaco and switch between example circuits
- Open and save `.kess` files, name documents, and recover an unsaved versioned browser draft
- Run live compilation, ERC, and canonical schematic-connectivity verification through WASM
- Auto-run OP/transient/AC/DC simulations in a Web Worker on initial load, example switch, SPICE import, and shared URL opening
- Click schematic components or wires to inspect live `ΔV`/`I`/`P` readouts, apply `-10%`/`+10%` quick-tweaks with auto-rerun, and plot `V`, `I`, `P`, or differential `V(A, B)` waveforms in 1 click
- Inspect interactive waveform, Bode, and DC plots with overlaid comparison traces and assertion results
- Explore the canonical schematic with zoom, fit, component/net search and reusable-block navigation
- Download nine visual, machine, EDA and physical-handoff formats with capability/loss information
- Share source and exact package versions in a compressed URL (compatible with `kess share` / `kessetsu_share_link`)
- Start from a [loaded divider](https://kessetsu.com/tools/voltage-divider/), [RC filter](https://kessetsu.com/tools/rc-lowpass/), [non-inverting op-amp](https://kessetsu.com/tools/non-inverting-opamp/), or [Zener regulator](https://kessetsu.com/tools/zener-regulator/) calculation and continue in the editor
- Create a provider-neutral task for an external agent, inspect its hash-bound source diff,
  run the proposal locally, and explicitly accept or undo it

Use your own AI agent through the CLI's stdin and versioned JSON contract. The Web Hub does not
embed a model or upload source: its proposal-review workflow lets any external agent hand back a
change that remains separate until the user reviews its diff and runs it through the same Core.

![Kessetsu Web Hub RC workspace](docs/assets/web-hub-workspace.png)

![Power amplifier simulation with 12 passing requirements](docs/assets/web-hub-power-amplifier.png)

## A small Kessetsu example

```kessetsu
net GND
net out

source V1 5V
resistor R1 1k

connect V1.plus, R1.p1 to out
connect V1.minus, R1.p2 to GND

simulate op
```

Compiling the same source in the CLI or Web Hub produces the same IR, diagnostics, and SPICE result.

## Quick start

The [guided installation page](https://kessetsu.com/install/) explains how to open your terminal, install, and try a circuit. No account, compiler, administrator access, manual extraction, or PATH editing is needed for the CLI installer.

Windows: open **Windows PowerShell**, paste, and press Enter:

```powershell
irm https://kessetsu.com/install.ps1 | iex
```

macOS or Linux: open **Terminal**, paste, and press Enter:

```sh
curl -fsSL https://kessetsu.com/install.sh | sh
```

On Windows, run `kess --version` in the same PowerShell session after installation. Otherwise, open a new terminal. Restart an already-running IDE/agent if it still cannot find the command, or use the full launcher path printed by the installer. Run the same installation command to update. These commands execute installer code from the website; inspect [PowerShell](webapp/public/install.ps1) or [POSIX](webapp/public/install.sh) source first if preferred. Installers verify archive/executable SHA-256 and version before replacing the managed launcher, and retain old bundles. Checksums are integrity checks, not publisher signatures.

Windows includes Ngspice. Linux/macOS simulation requires a separate trusted Ngspice installation: `brew install ngspice` on macOS with [Homebrew](https://brew.sh/), or `sudo apt-get update && sudo apt-get install ngspice` on Ubuntu/Debian. Other distributions use their package manager. Compile, check, and export do not require Ngspice; installers never silently execute privileged package installation.

### Manual installation

Ready-to-use packages remain available on [GitHub Releases](https://github.com/Stapimaz/Kessetsu/releases/latest) for Windows x86-64, Linux x86-64, macOS Intel, and macOS Apple Silicon, together with SHA-256 files, `INSTALL.txt`, and `release-manifest.json`.

Download the archive for your platform, extract the complete directory, then follow its `INSTALL.txt`. On Windows the first commands are:

```powershell
.\kess.exe --version
.\kess.exe check .\examples\rc_low_pass.kess
.\kess.exe test .\examples\rc_low_pass.kess
```

The Windows archive includes Ngspice. Linux and macOS users install `ngspice` with their package manager, run `ngspice -v`, and use the same commands with `./kess`. To make `kess` available from any directory, keep the extracted bundle in a permanent location and add that directory to user `PATH`; the bundled `INSTALL.txt` gives platform-specific details.

For a supervised agent loop, keep acceptance criteria separate from the design and optionally pin their exact hash:

```powershell
.\kess.exe test .\examples\agent_rc_design.kess `
  --requirements .\examples\agent_rc_requirements.kessreq `
  --format json
```

The response records `requirements.sha256`; pass that value back with `--requirements-sha256` when the supervising process must detect changed criteria.

### Build from source

Requirements:

- Rust `1.97.1` and the `wasm32-unknown-unknown` target
- `wasm-pack 0.13.1`
- npm with the Node version declared in [`.nvmrc`](.nvmrc)
- The repository sidecar for native Windows simulation, or `KESSETSU_NGSPICE` for an alternative simulator path

Build the CLI and check an example circuit:

```powershell
cd core
cargo build --release
cargo run --release -- check ../examples/rc_low_pass.kess
cargo run --release -- compile ../examples/rc_low_pass.kess --output ../examples/rc_low_pass.spice
```

Machine-readable output:

```powershell
cargo run --release -- check ../examples/rc_low_pass.kess --format json
```

Existing output files are not overwritten by default; intentional replacement requires `--force`. The [CLI reference](docs/reference/cli.md) defines commands, JSON fields, and exit codes. Continue with the [tutorial](docs/guides/tutorial.md), [cookbook](docs/guides/cookbook.md), [troubleshooting guide](docs/guides/troubleshooting.md), or [Why Kessetsu?](docs/guides/why-kessetsu.md).

Python and Jupyter users can install the optional local adapter from a source checkout or
release bundle. It invokes the CLI and preserves Core-owned semantics rather than embedding
a second simulator:

```sh
python -m pip install "./python[notebook]"
jupyter lab examples/notebooks/research-data-workflow.ipynb
# Or finite calibration plus holdout validation:
jupyter lab examples/notebooks/finite-parameter-fit.ipynb
```

See the [Python/Jupyter guide](docs/guides/python-notebooks.md) for simulations, parameter
study tables, research-data comparison, finite fitting, error handling and provenance.

## Build and verification

Run the repository's canonical quality gate from the root:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1
```

After dependency installation, this runs Rust formatting, Clippy, tests, the release build, WASM packaging, the production npm audit, Web linting, and the production build. If dependencies are already installed:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1 -SkipNpmInstall
```

Individual build surfaces:

```powershell
cd core
cargo test --all-targets
cargo build --release
wasm-pack build . --target web --out-dir pkg --release

cd ../webapp
npm.cmd ci
npm.cmd run build
```

`npm run build` regenerates the WASM package and completes the Web production build.

## Repository structure

- `core/`: Rust library, CLI, WASM adapter, test corpus, and Windows Ngspice runtime
- `examples/`: polished, runnable `.kess` circuits for new users
- `python/`: optional typed local adapter and Python contract tests
- `webapp/`: React/TypeScript zero-friction Web Hub
- `docs/`: user guides, language/CLI/model/export references and contributor architecture
- `scripts/verify.ps1`: root quality gate

## Important boundaries

- Backends consume typed Circuit IR only.
- Generated output does not replace physical validation or engineering review.
- Embedded-runtime provenance and licensing notes live in the [Ngspice runtime README](core/tools/ngspice/README.md).
- Kessetsu targets schematic-level analog/mixed-signal work; it does not provide PCB layout/DRC, RF/EM, thermal/reliability or laboratory validation. Tolerance/Monte Carlo studies describe the selected models and declared distributions, not production yield.
- [SECURITY.md](SECURITY.md) defines vulnerability reporting. The browser runs circuits locally and never sends their contents; the site may count anonymous page views without cookies; released versions and download checksums remain immutable.

## License

Kessetsu source code is available under the [GNU Affero General Public License v3.0 only](LICENSE) (`AGPL-3.0-only`). A separate [commercial license](COMMERCIAL_LICENSE.md) may be obtained from the copyright holder for closed-source service or product use without AGPL obligations.

Circuit sources and exported artifacts created with Kessetsu do not become subject to the AGPL merely because Kessetsu produced them. Third-party components retain their own licenses; distribution notices are included in release packages and the Web build. See [CONTRIBUTING.md](CONTRIBUTING.md) for the contribution policy.
