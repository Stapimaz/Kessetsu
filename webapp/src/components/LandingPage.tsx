import { ArrowRight, Bot, Globe2, Terminal } from 'lucide-react';
import { useEffect } from 'react';
import productVersionSource from '../../../VERSION?raw';
import { analyticsEnabled, countPage } from '../analytics';
import '../landing.css';
import '../home.css';
import { BrandWordmark } from './BrandWordmark';
import { WebHubPreview } from './WebHubPreview';

const productVersion = productVersionSource.trim();
const base = import.meta.env.BASE_URL;
const repository = 'https://github.com/Stapimaz/Kessetsu';
const assignmentExample = `${repository}/tree/main/examples/assignment-amplifier`;

// Measured by `kess test reference_design.kess --bench bench.kess` on the
// shipped four-stage amplifier example; keep in sync with that example.
const benchRows: ReadonlyArray<readonly [string, string, string]> = [
  ['gain at 1 kHz', '1142', '1000 – 1300'],
  ['lower −3 dB', '3.55 Hz', '≤ 20 Hz'],
  ['upper −3 dB', '280 kHz', '≥ 20 kHz'],
  ['power into 8 Ω', '2.70 W', '≥ 2 W'],
  ['THD at that power', '1.12 %', '< 3 %'],
  ['supply power', '8.83 W', '≤ 10 W'],
  ['input impedance', '20.7 kΩ', '≥ 2 kΩ'],
  ['output impedance', '1.91 Ω', '≤ 2 Ω'],
];

const exportsList = ['KiCad', 'LTspice', 'SPICE', 'SVG', 'PNG', 'PDF', 'BOM CSV', 'Schematic JSON', 'Handoff JSON'];

export function LandingPage() {
  useEffect(() => {
    document.documentElement.dataset.theme = 'dark';
    document.title = 'Kessetsu — Check whether a circuit meets its spec';
    countPage('/');
  }, []);

  return (
    <main className="landing-page">
      <header className="landing-header">
        <a className="landing-wordmark" href="./" aria-label="Kessetsu home">
          <BrandWordmark />
        </a>
        <nav className="landing-nav" aria-label="Main navigation">
          <a href="#paths">Students &amp; engineers</a>
          <a href="#checks">What is checked</a>
          <a href="#web-hub">Web Hub</a>
          <a href={`${base}install/`}>CLI &amp; MCP</a>
          <a href={`${base}docs/`}>Docs</a>
        </nav>
        <a className="button button-compact button-secondary" href="#editor">
          Open Web Hub <ArrowRight size={15} />
        </a>
      </header>

      <section className="landing-hero" aria-labelledby="hero-title">
        <div className="hero-copy">
          <p className="eyebrow">Analog circuit verification</p>
          <h1 id="hero-title">Know whether your circuit meets the spec.</h1>
          <p className="hero-lead">
            Kessetsu runs a circuit through Ngspice and checks each requirement (gain, bandwidth, output power,
            distortion, impedance) as PASS or FAIL with the measured value. Write the circuit, bring a SPICE netlist, or
            let your AI agent design against a test bench it cannot edit. Then export the schematic to KiCad or LTspice.
          </p>
          <div className="hero-actions">
            <a className="button button-primary" href="#editor">
              <Globe2 size={18} /> Open Web Hub
            </a>
            <a className="button button-secondary" href={`${base}install/`}>
              <Terminal size={18} /> Install CLI &amp; MCP
            </a>
          </div>
          <p className="hero-footnote">Free and open source. Runs locally or in your browser; no account.</p>
        </div>

        <figure className="hero-console bench-console" aria-label="Test bench result for a four-stage audio amplifier">
          <div className="console-bar">
            <code>examples/assignment-amplifier</code>
          </div>
          <pre>
            <span className="prompt">$</span> kess test design.kess --bench bench.kess{'\n'}
            {benchRows.map(([check, measured, limit]) => (
              <span className="bench-row" key={check}>
                <span className="pass">PASS</span>  {check.padEnd(18)}{measured.padStart(9)}  <span className="muted">{limit}</span>{'\n'}
              </span>
            ))}
            <span className="muted">…  +3 swing and gain checks</span>{'\n'}
            <span className="pass">11 / 11 passed</span>
          </pre>
          <div className="console-reject">
            <span className="fail">REJECTED</span>
            <span>Same bench, op-amp inside the amplifier module: <code>KES-B002</code> the bench allows only resistors, capacitors, diodes and transistors.</span>
          </div>
          <figcaption>
            Four-stage discrete audio amplifier, ±15 V. The bench owns the supplies, input, 8 Ω load and limits; the design only
            supplies the amplifier module.
          </figcaption>
        </figure>
      </section>

      <section className="landing-section paths-section" id="paths" aria-labelledby="paths-title">
        <div className="section-heading">
          <p className="eyebrow">Two ways in</p>
          <h2 id="paths-title">Same engine, whether it is homework or a product.</h2>
        </div>
        <div className="paths-grid">
          <article className="path-card">
            <span className="path-label"><Bot size={14} /> Students</span>
            <h3>Give your AI the assignment.</h3>
            <p>
              Connect Kessetsu to Claude Code, Cursor or another MCP client. Hand your agent the assignment and the bench, and
              it designs against real simulation instead of guessing. You get the circuit, a schematic, an LTspice file and a
              filled-in performance table, and every number can be traced to a check you can rerun.
            </p>
            <div className="path-links">
              <a className="text-link" href={assignmentExample}>See the amplifier assignment <ArrowRight size={14} /></a>
              <a className="text-link" href={`${base}install/`}>Connect your AI <ArrowRight size={14} /></a>
            </div>
          </article>
          <article className="path-card">
            <span className="path-label"><Terminal size={14} /> Engineers</span>
            <h3>Testbenches for analog circuits.</h3>
            <p>
              Keep the SPICE netlists you already have. Put supplies, stimulus, loads and limits in a bench, run
              <code>kess test</code> locally or in CI, and get a reproducible report with model provenance. A failing check
              tells you what was measured, not just that something broke.
            </p>
            <div className="path-links">
              <a className="text-link" href={`${base}docs/reference/cli/`}>CLI and bench reference <ArrowRight size={14} /></a>
              <a className="text-link" href={`${base}docs/guides/spice-import/`}>Use an existing netlist <ArrowRight size={14} /></a>
            </div>
          </article>
        </div>
      </section>

      <section className="landing-section checks-section" id="checks" aria-labelledby="checks-title">
        <div className="section-heading">
          <p className="eyebrow">What is checked</p>
          <h2 id="checks-title">Four layers, each stated plainly.</h2>
        </div>
        <ol className="checks-list">
          <li>
            <strong>Structure, before simulation</strong>
            <p>
              Floating pins, shorted sources, nets without a DC path to ground, loops of voltage sources. Ngspice will report
              10 mV for 1 mA flowing into an isolated capacitor; Kessetsu stops and names the net.
            </p>
          </li>
          <li>
            <strong>Simulation</strong>
            <p>Ngspice operating point, DC sweep, AC and transient analyses, on built-in models or your own model files.</p>
          </li>
          <li>
            <strong>Requirements</strong>
            <p>
              Gain, cutoff, phase, THD, output power, efficiency, impedance, settling and more, each a PASS or FAIL line with
              the measured value, in the terminal, in JSON for agents, or as a Markdown report.
            </p>
          </li>
          <li>
            <strong>Ownership</strong>
            <p>
              A bench fixes supplies, loads and limits. The design under test cannot contain ideal sources, its own device
              models or precharged nodes unless the bench allows them.
            </p>
          </li>
        </ol>
        <p className="checks-scope">
          A PASS covers the stated circuit, models and conditions. It does not cover part-to-part spread, temperature drift,
          safe operating area or PCB layout. <a href={`${base}docs/guides/parameter-studies/`}>Parameter studies</a> sweep
          tolerances and temperature; a prototype covers the rest.
        </p>
      </section>

      <section className="landing-section hub-section" id="web-hub" aria-labelledby="hub-title">
        <div className="hub-copy">
          <p className="eyebrow">No install</p>
          <h2 id="hub-title">Or open the editor in your browser.</h2>
          <p>
            Edit <code>.kess</code> or paste a SPICE netlist. The schematic is drawn and the simulation runs as you type; click a
            part to read its voltage, current and power, then download KiCad, LTspice or SVG. Your circuit stays on your
            machine.
          </p>
          <div className="path-links">
            <a className="text-link" href="#editor">Open Web Hub <ArrowRight size={14} /></a>
            <a className="text-link" href={`${base}docs/guides/tutorial/`}>Five-minute tutorial <ArrowRight size={14} /></a>
          </div>
        </div>
        <WebHubPreview />
      </section>

      <section className="landing-section outputs-section" aria-labelledby="outputs-title">
        <h2 id="outputs-title" className="outputs-title">Hand off to the tools you already use</h2>
        <ul className="outputs-row">
          {exportsList.map((format) => <li key={format}>{format}</li>)}
        </ul>
      </section>

      <footer className="landing-footer" role="contentinfo">
        <div>
          <strong>Kessetsu {productVersion}</strong>
          <span>© 2026 Stapimaz · AGPL-3.0-only · {analyticsEnabled ? 'Anonymous page counts, no cookies, never your circuits' : 'No telemetry'}</span>
        </div>
        <nav aria-label="Footer navigation">
          <a href={`${base}docs/`}>Docs</a>
          <a href={`${base}install/`}>Install CLI &amp; MCP</a>
          <a href={`${base}changelog/`}>Changelog</a>
          <a href={`${base}tools/`}>Calculators</a>
          <a href={repository}>Source</a>
          <a href={`${repository}/issues`}>Feedback</a>
        </nav>
      </footer>
    </main>
  );
}
