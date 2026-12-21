import {
  ArrowRight,
  Bot,
  Check,
  CircuitBoard,
  FileDown,
  Globe2,
  ShieldCheck,
  Terminal,
} from 'lucide-react';
import { useEffect } from 'react';
import productVersionSource from '../../../VERSION?raw';
import { analyticsEnabled, countPage } from '../analytics';
import '../landing.css';
import { BrandWordmark } from './BrandWordmark';
import { HeroConsole } from './HeroConsole';
import { WebHubPreview } from './WebHubPreview';

const exports = ['SVG', 'PNG', 'PDF', 'Schematic JSON', 'SPICE', 'KiCad', 'LTspice', 'BOM CSV', 'Handoff JSON'];
const productVersion = productVersionSource.trim();

function GitHubMark({ size = 15 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
      <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27s1.36.09 2 .27c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
    </svg>
  );
}

export function LandingPage() {
  useEffect(() => {
    document.documentElement.dataset.theme = 'dark';
    document.title = 'Kessetsu — Ngspice simulation, testbenches and auto-schematics';
    countPage('/');
  }, []);

  return (
    <main className="landing-page">
      <header className="landing-header">
        <a className="landing-wordmark" href="./" aria-label="Kessetsu home">
          <BrandWordmark />
        </a>
        <nav className="landing-nav" aria-label="Main navigation">
          <a href="#modes" className="nav-desktop-only">Ways to work</a>
          <a href="#agent-workflow" className="nav-desktop-only">Agent workflow</a>
          <a href="#web-hub" className="nav-desktop-only">Web Hub</a>
          <a href={`${import.meta.env.BASE_URL}install/`}>CLI &amp; MCP</a>
          <a href={`${import.meta.env.BASE_URL}docs/`}>Docs</a>
          <a
            href="https://github.com/Stapimaz/Kessetsu"
            className="nav-github"
            target="_blank"
            rel="noreferrer"
          >
            <GitHubMark size={14} /> GitHub
          </a>
        </nav>
        <a className="button button-compact button-secondary" href="#editor">
          Open Web Hub <ArrowRight size={15} />
        </a>
      </header>

      <section className="landing-hero" aria-labelledby="hero-title">
        <div className="hero-copy">
          <p className="eyebrow">SPICE Simulation · Auto-Schematic · AI Agent Verification</p>
          <h1 id="hero-title">Circuit engineering you can execute.</h1>
          <p className="hero-lead">
            Write a circuit or paste an existing SPICE netlist. Kessetsu simulates it with Ngspice, draws the schematic
            automatically, and checks whether your engineering requirements actually pass—in your browser, connected to
            your AI coding tool, or from the terminal.
          </p>
          <div className="hero-actions">
            <a className="button button-primary" href="#editor">
              <Globe2 size={18} /> Open Web Hub
            </a>
            <a className="button button-secondary" href={`${import.meta.env.BASE_URL}install/`}>
              <Terminal size={18} /> Install CLI &amp; MCP
            </a>
          </div>
          <div className="trust-line">
            <span><Check size={15} /> Standard SPICE (.cir, .sp) &amp; .kess</span>
            <span><Check size={15} /> Works with Claude, Cursor &amp; VS Code</span>
            <span><Check size={15} /> Real Ngspice simulation</span>
            <span><Check size={15} /> Open source (AGPL-3.0; your circuits stay yours)</span>
            <span><Check size={15} /> Local WASM · No account</span>
          </div>
        </div>

        <HeroConsole />
      </section>

      <section className="landing-section modes-section" id="modes" aria-labelledby="modes-title">
        <div className="section-heading">
          <p className="eyebrow">Three ways to use Kessetsu</p>
          <h2 id="modes-title">Start in your browser, connect your AI, or run in the terminal.</h2>
          <p>
            Every workflow uses the same Rust simulation and requirement-checking core. Start immediately in your browser with zero setup, or install Kessetsu once for your AI coding assistant and terminal.
          </p>
        </div>
        <div className="modes-grid">
          <article className="mode-card">
            <div className="mode-card-top">
              <span className="mode-badge"><Globe2 size={14} /> Browser · Web Hub</span>
              <h3>Use it in your browser</h3>
              <p>
                Open a starter example, write <code>.kess</code>, or import an existing SPICE netlist. Inspect the automatic schematic,
                explore interactive Bode and transient plots, and export to KiCad, LTspice, or SVG with zero installation.
              </p>
            </div>
            <div className="mode-card-foot">
              <code>kessetsu.com/#editor</code>
              <a className="text-link" href="#editor">Open Web Hub <ArrowRight size={14} /></a>
            </div>
          </article>

          <article className="mode-card is-highlighted">
            <div className="mode-card-top">
              <span className="mode-badge"><Bot size={14} /> AI Assistant · MCP (kess mcp)</span>
              <h3>Use it with your AI</h3>
              <p>
                Connect Claude Code, Cursor, VS Code, Claude Desktop, or Windsurf. When you ask your AI to design or debug a circuit,
                it calls Kessetsu locally to run Ngspice and check whether your requirements pass.
              </p>
            </div>
            <div className="mode-card-foot">
              <code>claude mcp add -s user kessetsu -- kess mcp</code>
              <a className="text-link" href={`${import.meta.env.BASE_URL}install/`}>Connect your AI tool <ArrowRight size={14} /></a>
            </div>
          </article>

          <article className="mode-card">
            <div className="mode-card-top">
              <span className="mode-badge"><Terminal size={14} /> Terminal &amp; CI · CLI (kess test)</span>
              <h3>Use it from the terminal</h3>
              <p>
                Check circuit connections, run Ngspice simulations, sweep component tolerances, and enforce pass/fail requirements from your command line,
                scripts, or GitHub Actions pipelines.
              </p>
            </div>
            <div className="mode-card-foot">
              <code>kess test amp.cir --bench bench.kess</code>
              <a className="text-link" href={`${import.meta.env.BASE_URL}docs/reference/cli/`}>CLI reference <ArrowRight size={14} /></a>
            </div>
          </article>
        </div>
      </section>

      <section className="landing-section workflow-section" id="agent-workflow" aria-labelledby="workflow-title">
        <div className="section-heading">
          <p className="eyebrow">Closed-loop checking</p>
          <h2 id="workflow-title">Give your agent requirements, not blind trust.</h2>
          <p>AI models can suggest circuits that look plausible on paper but fail electrically. Kessetsu puts real Ngspice simulation and locked pass/fail checks in the loop.</p>
        </div>
        <ol className="workflow-grid">
          <li>
            <span className="step-number">01</span>
            <strong>Set the goal (bench)</strong>
            <p>Write the target limits—gain, cutoff, power, distortion—together with the supplies, input and load in a bench file. The AI designs the circuit; the bench decides whether it passes.</p>
          </li>
          <li>
            <span className="step-number">02</span>
            <strong>Write or import a circuit</strong>
            <p>Work with standard SPICE netlists (<code>.cir</code>, <code>.sp</code>) or readable <code>.kess</code> source in the browser, through your AI assistant, or from the CLI.</p>
          </li>
          <li>
            <span className="step-number">03</span>
            <strong>Check connections &amp; simulate</strong>
            <p>Electrical Rules Check (ERC) catches floating nets, nets with no DC path and source loops that Ngspice would otherwise “solve”; Ngspice then runs and grades every requirement as PASS or FAIL with the measured value.</p>
          </li>
          <li>
            <span className="step-number">04</span>
            <strong>Inspect &amp; export</strong>
            <p>Review the connectivity-verified schematic and waveform plots, then export to KiCad, LTspice, SPICE, SVG, PNG, PDF, or BOM CSV.</p>
          </li>
        </ol>
        <p className="provider-note">
          <ShieldCheck size={18} />
          <span>Kessetsu is AI-provider independent. Connect any agent via <code>kess mcp</code> or the versioned JSON CLI; see the <a href={`${import.meta.env.BASE_URL}docs/guides/agent-workflow/`}>agent workflow guide</a>.</span>
        </p>
      </section>

      <section className="landing-section hub-section" id="web-hub" aria-labelledby="hub-title">
        <div className="hub-copy">
          <p className="eyebrow">Zero-install browser workspace</p>
          <h2 id="hub-title">The complete workflow, in your browser.</h2>
          <p>
            Edit <code>.kess</code> or convert SPICE netlists, inspect a live schematic with auto-simulation on load, switch seamlessly between schematic and
            high-readability plots, and export engineering artifacts without an account.
          </p>
          <ul className="check-list">
            <li><Check size={16} /><span>Click a part or wire to read its voltage, current and power</span></li>
            <li><Check size={16} /><span>Bode, transient and DC plots with PASS/FAIL checks</span></li>
            <li><Check size={16} /><span>Share a circuit as a link, or start from one of <a href={`${import.meta.env.BASE_URL}tools/`}>four calculators</a></span></li>
          </ul>
          <p className="scope-note">
            36 built-in transistor, diode and op-amp models, or your own model files.{' '}
            <a href={`${import.meta.env.BASE_URL}docs/guides/tutorial/`}>Follow the tutorial</a> or{' '}
            <a href={`${import.meta.env.BASE_URL}docs/guides/spice-import/`}>bring an existing SPICE netlist</a>.
          </p>
          <details className="hub-advanced">
            <summary>Sweeps, tolerance studies &amp; measured CSV comparison</summary>
            <p>Use <a href={`${import.meta.env.BASE_URL}docs/guides/parameter-studies/`}>parameter studies</a> to compare component choices, loads, temperatures and tolerances. Keep failed cases alongside successful ones.</p>
            <p>Bring measured CSV data into <a href={`${import.meta.env.BASE_URL}docs/guides/research-data/`}>research comparison</a> to inspect residuals against a simulation or reference dataset.</p>
          </details>
        </div>
        <WebHubPreview />
      </section>

      <section className="landing-section engine-section" id="outputs" aria-labelledby="engine-title">
        <div className="section-heading compact-heading">
          <p className="eyebrow">Shared engineering core</p>
          <h2 id="engine-title">Simulate once. Export anywhere.</h2>
        </div>
        <div className="engine-flow" aria-label="Kessetsu shared Core architecture">
          <div className="surface-card"><Globe2 size={20} /><span>Browser</span><strong>Web Hub</strong></div>
          <span className="flow-arrow">→</span>
          <div className="core-card"><CircuitBoard size={22} /><span>Kessetsu Rust Core</span><small>SPICE &amp; .kess · ERC · Ngspice · 36&nbsp;Models · Auto-Layout · Share&nbsp;URLs</small></div>
          <span className="flow-arrow">←</span>
          <div className="surface-card"><Terminal size={20} /><span>AI Agents &amp; CI</span><strong>MCP Server + CLI</strong></div>
        </div>
        <div className="export-row">
          <FileDown size={18} aria-hidden="true" />
          {exports.map((format) => <span key={format}>{format}</span>)}
        </div>
      </section>

      <section className="final-cta" aria-labelledby="final-cta-title">
        <div>
          <p className="eyebrow">Start engineering</p>
          <h2 id="final-cta-title">Open a live circuit in seconds, or connect your AI agent locally.</h2>
        </div>
        <div className="hero-actions">
          <a className="button button-primary" href="#editor">
            <Globe2 size={18} /> Open Web Hub
          </a>
          <a className="button button-secondary" href={`${import.meta.env.BASE_URL}install/`}>
            <Terminal size={18} /> Install CLI &amp; MCP
          </a>
          <a
            className="button button-secondary"
            href="https://github.com/Stapimaz/Kessetsu"
            target="_blank"
            rel="noreferrer"
          >
            <GitHubMark size={17} /> View on GitHub
          </a>
        </div>
      </section>

      <footer className="landing-footer" role="contentinfo">
        <div>
          <strong>Kessetsu {productVersion}</strong>
          <span>
            © 2026 Stapimaz ·{' '}
            <a href="https://github.com/Stapimaz/Kessetsu/blob/main/LICENSE" target="_blank" rel="noreferrer">AGPL-3.0-only</a>{' '}
            (generated circuits &amp; exports stay yours) ·{' '}
            {analyticsEnabled ? 'Anonymous page counts, no cookies, never your circuits' : 'No telemetry'}
          </span>
        </div>
        <nav aria-label="Footer navigation">
          <a href={`${import.meta.env.BASE_URL}docs/`}>Docs</a>
          <a href={`${import.meta.env.BASE_URL}install/`}>Install CLI &amp; MCP</a>
          <a href={`${import.meta.env.BASE_URL}changelog/`}>Changelog</a>
          <a href={`${import.meta.env.BASE_URL}tools/`}>Calculators</a>
          <a href="https://github.com/Stapimaz/Kessetsu">GitHub</a>
          <a href="https://github.com/Stapimaz/Kessetsu/issues">Feedback</a>
        </nav>
      </footer>
    </main>
  );
}

