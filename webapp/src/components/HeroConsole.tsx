import { Check, ExternalLink, RotateCcw } from 'lucide-react';
import { type CSSProperties, useState } from 'react';

const command = 'kess test claude-opus-5.5.kess --bench bench.kess';
const exampleUrl = 'https://github.com/Stapimaz/Kessetsu/tree/main/examples/assignment-amplifier';

interface BenchCheckRow {
  code: string;
  expr: string;
  limit: string;
  actual: string;
}

// Real `kess test` output from examples/assignment-amplifier/agent-designs/claude-opus-5.5.kess
// evaluated against the unchanged human-owned examples/assignment-amplifier/bench.kess.
const checks: readonly BenchCheckRow[] = [
  { code: 'KES-T001', expr: 'gain_at(V(OUT),V(IN),1kHz)', limit: '>= 1000', actual: '1147' },
  { code: 'KES-T003', expr: 'lower_cutoff(V(OUT),V(IN),1kHz)', limit: '<= 20 Hz', actual: '4.50 Hz' },
  { code: 'KES-T004', expr: 'upper_cutoff(V(OUT),V(IN),1kHz)', limit: '>= 20 kHz', actual: '616 kHz' },
  { code: 'KES-T005', expr: 'output_power(V(OUT),RL)', limit: '>= 2 W', actual: '2.94 W' },
  { code: 'KES-T006', expr: 'thd(V(OUT),1kHz)', limit: '< 3 %', actual: '0.34 %' },
  { code: 'KES-T007', expr: 'supply_power(VCC,VEE)', limit: '<= 10 W', actual: '8.44 W' },
  { code: 'KES-T009', expr: 'impedance(V(OUT2),I(VT),1kHz)', limit: '<= 2 Ω', actual: '1.08 Ω' },
];

const step = (index: number) => ({ '--step': index }) as CSSProperties;

/**
 * Real bench evaluation output for the flagship four-stage discrete audio amplifier.
 * Renders the full console state immediately visible at t = 0; clicking "Rerun" replays
 * the check sequence without hiding content on initial page load.
 */
export function HeroConsole() {
  const [run, setRun] = useState(0);
  const isReplaying = run > 0;

  return (
    <div className="hero-console" aria-label="Kessetsu real bench check example">
      <div className="console-bar">
        <span /><span /><span />
        <code>bench.kess · 4-stage audio amp</code>
        <small className="console-bar-tag">Ngspice · MCP · CLI</small>
        <button
          type="button"
          className="console-rerun"
          onClick={() => setRun((value) => value + 1)}
          aria-label="Replay the bench check output"
        >
          <RotateCcw size={11} /> Rerun
        </button>
      </div>
      <div className="requirement-note">
        <div className="requirement-note-head">
          <small>FLAGSHIP BENCH · ±15 V · 8 Ω LOAD · DISCRETE PARTS ONLY</small>
          <a
            className="requirement-link"
            href={exampleUrl}
            target="_blank"
            rel="noreferrer"
          >
            examples/assignment-amplifier <ExternalLink size={11} />
          </a>
        </div>
        <p>Human-owned bench grades an AI-designed 4-stage BJT amplifier (gain 1000–1300, 20 Hz–20 kHz, ≥ 2 W at &lt; 3 % THD).</p>
      </div>
      <div className={`console-run${isReplaying ? ' is-replaying' : ''}`} key={run}>
        <pre>
          <span className="check-row console-cmd-row">
            <span className="prompt">$</span>{' '}
            <span className="typed" style={{ '--chars': command.length } as CSSProperties}>{command}</span>
          </span>
          {checks.map((item, index) => (
            <span className="check-row" style={step(index)} key={item.code}>
              <span className="check-main">
                <span className="check-state">
                  <span className="check-run">[RUN ]</span>
                  <span className="pass">[PASS]</span>
                </span>{' '}
                <span className="muted">{item.code}</span>{' '}
                <span className="check-expr">{item.expr}</span>
              </span>
              <span className="check-values">
                <span className="muted">{item.limit}</span>{' '}
                <span className="check-value">(actual: {item.actual})</span>
              </span>
            </span>
          ))}
          <span className="check-row check-more muted" style={step(checks.length)}>
            +6 checks passed: gain &lt;= 1300 · Zin &gt;= 2 kΩ · swing &gt;= ±8 V · DC offset &lt;= 250 mV
          </span>
        </pre>
        <div className="console-artifacts">
          <span style={step(0)}>DUT policy: discrete only</span>
          <span style={step(1)}>ERC: 0 errors</span>
          <span style={step(2)}>Exports: KiCad · LTspice · SVG · BOM</span>
        </div>
        <div className="console-result">
          <span><Check size={15} /> 13 / 13 bench checks passed</span>
          <small>Ngspice · 4 min 46 s via kess mcp</small>
        </div>
      </div>
    </div>
  );
}
