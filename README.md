# Kessetsu

[**Try live in browser (no install)**](https://kessetsu.com/#editor) · [Install CLI & MCP](https://kessetsu.com/install/) · [Documentation](docs/README.md) · [Agent workflow](docs/guides/agent-workflow.md) · [Amplifier benchmark](examples/assignment-amplifier/) · [Supported domain](docs/reference/supported-domain.md)

**Circuit engineering you can execute.** Write a circuit in a small text language or bring an existing SPICE netlist. Kessetsu checks topology before simulation, runs real Ngspice, draws a connectivity-verified schematic automatically, and grades every requirement (gain, bandwidth, output power, distortion, impedance, dissipation) as PASS or FAIL with the measured value. Export the result to KiCad, LTspice, SPICE, and a BOM. The same Rust core runs locally in the browser via WebAssembly (nothing is uploaded), as a CLI for scripts and CI, and as a stdio MCP server (`kess mcp`) so AI agents design against real simulation instead of guesswork.

```text
$ kess test examples/assignment-amplifier/agent-designs/claude-opus-5.5.kess --bench examples/assignment-amplifier/bench.kess
[PASS] KES-T001 gain_at(V(OUT),V(IN),1kHz) >= 1000 (actual: 1147)
...
[PASS] KES-T003 lower_cutoff(V(OUT),V(IN),1kHz) <= 20 Hz (actual: 4.503 Hz)
[PASS] KES-T004 upper_cutoff(V(OUT),V(IN),1kHz) >= 20 kHz (actual: 615.7 kHz)
[PASS] KES-T005 output_power(V(OUT),RL,10ms,20ms) >= 2 W (actual: 2.943 W)
[PASS] KES-T006 thd(V(OUT),1kHz,10ms,20ms,hann) < 3 % (actual: 0.338 %)
[PASS] KES-T007 supply_power(V(VCC),I(VP),V(VEE),I(VN),10ms,20ms) <= 10 W (actual: 8.442 W)
...
[PASS] KES-T009 impedance(V(OUT2),I(VT),1kHz) <= 2 Ω (actual: 1.076 Ω)
...
[PASS] KES-T012 value(V(OUT)) > -250 mV (actual: 45.69 mV)
[PASS] KES-T013 value(V(OUT)) < 250 mV (actual: 45.69 mV)
[SUCCESS] All assertions passed.
```

That output checks a four-stage discrete audio amplifier (±15 V, 8 Ω) against all thirteen assertions of a human-owned test bench (`examples/assignment-amplifier/bench.kess`). Fresh Claude and Gemini agents each designed a passing discrete topology through `kess mcp` in under five minutes while prevented by the bench's `dut` policy from using ideal sources, op-amps, or invented models. Both agent designs, the bench, and a reference design live in [`examples/assignment-amplifier`](examples/assignment-amplifier/).

![Kessetsu Web Hub showing the four-stage discrete audio amplifier source, auto-generated schematic, and 9 passing Ngspice requirements](docs/assets/web-hub-workspace.png)

- **Courses & labs:** check your own circuit against an instructor-owned bench (`--bench`), catch wiring and bias errors before the breadboard, and generate a Markdown performance table (`--report`) that preserves an empty hand-calculation column beside every simulated result.
- **Engineers & CI:** keep existing SPICE netlists (`.SUBCKT` works directly as a design under test), lock supplies, loads, and limits in a bench or `.kessreq` file, and run `kess test --format json` locally or in CI.

Before simulating, Kessetsu's structural Electrical Rules Check (ERC) rejects topologies Ngspice would otherwise "solve" with pseudo-transient ramp artifacts—such as a net with no DC path to ground (1 mA into an isolated 1 µF reads 10 mV) or a closed loop of voltage sources and inductors. A PASS is simulation evidence for the stated models and conditions, not a hardware guarantee.

## Quick start

No account, compiler, or administrator access is required. Open the [browser Web Hub](https://kessetsu.com/#editor) immediately, or install the local CLI & MCP server ([guided install page](https://kessetsu.com/install/)):

- **Windows (PowerShell):** `irm https://kessetsu.com/install.ps1 | iex` ([inspect script](webapp/public/install.ps1))
- **macOS / Linux:** `curl -fsSL https://kessetsu.com/install.sh | sh` ([inspect script](webapp/public/install.sh))
- **Prefer not to pipe to a shell?** Download SHA-256-checksummed archives from [GitHub Releases](https://github.com/Stapimaz/Kessetsu/releases/latest) or [build from source](#build-from-source).

Connect an AI agent via MCP in one command (or point Claude Desktop / Cursor / Windsurf / VS Code at `kess mcp`—see [`.mcp.json`](https://github.com/Stapimaz/Kessetsu/blob/main/.mcp.json) and the [agent workflow guide](docs/guides/agent-workflow.md)):

```sh
claude mcp add -s user kessetsu -- kess mcp
kess --version
```

On Windows, Ngspice is bundled and ready immediately. On macOS or Linux, compile, ERC, schematic rendering, and exports work immediately; simulation requires a separate system Ngspice (`brew install ngspice` on macOS, `sudo apt-get install ngspice` on Ubuntu/Debian, `sudo dnf install ngspice` on Fedora, or `sudo pacman -S ngspice` on Arch). Installers verify SHA-256 checksums and versions before swapping launchers and keep previous bundles for recovery; checksums verify integrity, not publisher code signatures.

## A 12-line Kessetsu circuit

```kessetsu
net GND
net IN
net OUT
source VIN ac(1V)
resistor R1 1k
capacitor C1 159.15nF
connect VIN.plus, R1.p1 to IN
connect R1.p2, C1.p1 to OUT
connect VIN.minus, C1.p2 to GND
simulate ac dec 40 10Hz 100kHz
assert gain_at(V(OUT), V(IN), 100Hz) > 0.99
assert upper_cutoff(V(OUT), V(IN)) >= 990Hz
```

Run `kess test filter.kess` (or paste into [Web Hub](https://kessetsu.com/#editor)): Kessetsu validates connectivity, generates the canonical SPICE deck, runs Ngspice, renders the schematic, and grades both frequency-domain requirements automatically.

## Current capabilities

- **SPICE & `.kess` input:** Direct `.kess` and supported Ngspice netlists (`--input auto|kess|spice`) across every command, with 36 built-in semiconductor and op-amp models (including datasheet-anchored `BC337`/`BD139`/`BD140`/`TIP31C`/`TIP32C`, `LM358`/`TL072`, Zeners, LEDs, JFETs, MOSFETs, and `KESSETSU_*`), inline `.model`, linear dependent sources (`vcvs`/`vccs`/`ccvs`/`cccs`), coupled inductors (`couple`/`K`), switches (`switch`), 4-terminal MOSFET bulk, `.param` math expressions, reusable modules, `initial` (`.ic`), and hash-verified local `.lib`/`.mod` models with per-design `<name>.kessetsu.lock` files.
- **Structural ERC & honest Ngspice runner:** Pre-simulation ERC catches floating pins, shorted sources, ambiguous ground, nets without a DC path to ground (`KES-E010`), voltage-defined/inductor loops (`KES-E011`), and dangling nets (`KES-E012`), translating Ngspice diagnostics back to source names across OP, transient, AC, and DC sweeps with differential `V(A, B)` probes and engineering measurements (`gain_at`, `lower_cutoff`, `upper_cutoff`, `thd`, `impedance`, `supply_power`, `output_power`, `efficiency`, `dissipation`, `rise_time`, `settling_time`, and more).
- **Human-owned `--bench` & MCP (`kess mcp`):** Built-in stdio MCP server exposing 12 tools (`kessetsu_guide`, `kessetsu_capabilities`, `kessetsu_check`, `kessetsu_simulate`, `kessetsu_test`, `kessetsu_render_schematic`, `kessetsu_export`, `kessetsu_import_spice`, `kessetsu_tool`, `kessetsu_study_plan`, `kessetsu_study_run`, `kessetsu_share_link`), human-owned `--bench` harnesses with `dut` policies, hash-pinned `.kessreq` files, `--report` Markdown tables, `kess capabilities --format json`, and compact `kessetsu.cli.v1` JSON over stdin.
- **Connectivity-verified auto-schematics & 9 exports:** Canonical `kessetsu.schematic.v3` engine with geometric connectivity proof exporting SVG, PNG, PDF, Schematic JSON, SPICE, KiCad `.kicad_sch`, LTspice `.asc`, BOM CSV, and Handoff JSON (`kessetsu.export.v3`).
- **Zero-upload browser WASM Hub:** The exact Rust Core compiled to WebAssembly with zero-click auto-simulate on load, interactive schematic `ΔV`/`I`/`P` probing and `-10%`/`+10%` quick-tweak, interactive waveform/Bode/DC plots, clickable `kess share` URLs, and four analytical [circuit calculators](https://kessetsu.com/tools/) (`voltage-divider`, `rc-lowpass`, `non-inverting-opamp`, `zener-regulator`).
- **Parameter studies, lab CSV comparison & Python:** Deterministic multi-condition sweeps, tolerance corners, temperature grids, and seeded Monte Carlo (`kess study`), local CSV residual comparison (`kess data`), calibration/holdout fitting (`kess fit`), portable research packages, and an optional [Python/Jupyter adapter](docs/guides/python-notebooks.md).

Read the [documentation](https://kessetsu.com/docs/) and [changelog](https://kessetsu.com/changelog/) on the website. The [architecture](docs/architecture.md), [component and simulation reference](docs/reference/supported-domain.md), and [measurement reference](docs/reference/measurements.md) define technical behavior and assumptions.

## Web Hub

[Kessetsu Web Hub](https://kessetsu.com/#editor) runs the same canonical Rust Core in the browser through WebAssembly—no separate web engine, no account, and no circuit uploads:

- Edit `.kess` in Monaco, import supported SPICE netlists, switch examples, save locally, and recover unsaved browser drafts
- Run live ERC, geometric schematic connectivity checks, and automatic OP/transient/AC/DC simulations in a Web Worker
- Click schematic components or wires for live `ΔV`/`I`/`P` readouts, `-10%`/`+10%` quick-tweak reruns, and 1-click `V`/`I`/`P`/`V(A, B)` waveform plotting
- Export all nine visual, machine, EDA, and physical-handoff formats, or share a compressed URL fragment compatible with `kess share`
- Start from the [voltage divider](https://kessetsu.com/tools/voltage-divider/), [RC filter](https://kessetsu.com/tools/rc-lowpass/), [non-inverting op-amp](https://kessetsu.com/tools/non-inverting-opamp/), or [Zener regulator](https://kessetsu.com/tools/zener-regulator/) calculators, run parameter studies, compare local CSV lab captures, or review hash-bound external agent proposals locally

![Power amplifier simulation with interactive ΔV/I/P probing, quick-tweak, and 12 passing requirements](docs/assets/web-hub-power-amplifier.png)

## Manual installation & build from source

### Manual installation

Prebuilt archives are published on [GitHub Releases](https://github.com/Stapimaz/Kessetsu/releases/latest) for Windows x86-64, Linux x86-64, macOS Intel, and macOS Apple Silicon, together with `.sha256` files, `INSTALL.txt`, and `release-manifest.json`. Extract the complete archive and follow `INSTALL.txt`:

```powershell
.\kess.exe --version
.\kess.exe check .\examples\rc_low_pass.kess
.\kess.exe test .\examples\rc_low_pass.kess
```

For a supervised agent or CI loop, separate requirements from the design with `--bench` or `--requirements` (and optional hash pinning):

```powershell
.\kess.exe test .\examples\agent_rc_design.kess `
  --requirements .\examples\agent_rc_requirements.kessreq `
  --format json
```

### Build from source

Requirements:

- Rust `1.97.1` with the `wasm32-unknown-unknown` target
- `wasm-pack 0.13.1`
- npm with the Node version declared in [`.nvmrc`](.nvmrc)
- The repository Ngspice sidecar on Windows, or system `ngspice` / `KESSETSU_NGSPICE` on Linux and macOS

```powershell
cd core
cargo build --release
cargo run --release -- check ../examples/rc_low_pass.kess
cargo run --release -- test ../examples/rc_low_pass.kess --format json
```

Run the canonical repository quality gate from the root:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify.ps1
```

Use `-SkipNpmInstall` when `webapp/node_modules` is already installed. Existing output files not generated by Kessetsu require `--force`. See the [CLI reference](docs/reference/cli.md), [tutorial](docs/guides/tutorial.md), [cookbook](docs/guides/cookbook.md), [troubleshooting guide](docs/guides/troubleshooting.md), and [Why Kessetsu?](docs/guides/why-kessetsu.md).

Python and Jupyter users can install the optional local adapter from a source checkout or release bundle (it invokes `kess` rather than embedding a second simulator):

```sh
python -m pip install "./python[notebook]"
jupyter lab examples/notebooks/research-data-workflow.ipynb
```

See the [Python/Jupyter guide](docs/guides/python-notebooks.md) for simulations, parameter studies, research-data comparison, and finite fitting.

## Repository structure

- `core/`: Rust library, CLI, MCP server, WASM adapter, test corpus, and minimized Windows Ngspice runtime
- `examples/`: runnable `.kess` circuits, benches, studies, notebooks, and local-model examples
- `python/`: optional typed local Python/Jupyter adapter and contract tests
- `webapp/`: React/TypeScript zero-upload Web Hub and static documentation site
- `docs/`: user guides, language/CLI/model/export references, and contributor architecture
- `scripts/verify.ps1`: root quality gate

## Important boundaries

- Backends consume typed Circuit IR only; generated output never replaces physical validation or engineering review.
- Windows simulation bundles an unmodified, minimized Ngspice 46 console runtime under [`core/tools/ngspice/`](core/tools/ngspice/README.md) extracted from the official SourceForge release archive (`ngspice-46_64.7z`) with recorded SHA-256 hashes and upstream license files; Linux and macOS use a version-probed system `ngspice` or `KESSETSU_NGSPICE`.
- Kessetsu targets schematic-level analog and mixed-signal design; it does not provide PCB layout/DRC, RF/EM, thermal/reliability analysis, or laboratory validation. Built-in op-amp macromodels draw zero supply-rail current, and tolerance/Monte Carlo studies describe the selected models and declared distributions rather than production yield.
- [SECURITY.md](SECURITY.md) defines vulnerability reporting. Web Hub runs circuits locally and never sends circuit source or results; a deployment may optionally count anonymous page views without cookies while honoring Do Not Track / Global Privacy Control; released versions and download checksums remain immutable.

## License

Kessetsu source code is licensed under the [GNU Affero General Public License v3.0 only](LICENSE) (`AGPL-3.0-only`). A separate [commercial license](COMMERCIAL_LICENSE.md) may be obtained from the copyright holder for closed-source service or product use without AGPL obligations.

Circuit sources and exported artifacts created with Kessetsu do not become subject to the AGPL merely because Kessetsu produced them. Third-party components retain their own licenses; distribution notices are included in release packages and the Web build. See [CONTRIBUTING.md](CONTRIBUTING.md) for the contribution policy.
