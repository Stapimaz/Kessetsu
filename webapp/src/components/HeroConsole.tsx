import { Check, RotateCcw } from 'lucide-react';
import { type CSSProperties, useState } from 'react';

const command = 'kess test rc_low_pass.kess';

// [label, measured value, limit]; spacing keeps the columns aligned in the monospace console.
const checks: ReadonlyArray<readonly [string, string, string]> = [
  ['dc passband gain  = ', '1.000      ', '(requires > 0.99)'],
  ['-3 dB cutoff      = ', '1.000 kHz  ', '(requires 990 Hz .. 1.01 kHz)'],
  ['phase @ 1.000 kHz = ', '-45.0°     ', '(requires -46° .. -44°)'],
];

const step = (index: number) => ({ '--step': index }) as CSSProperties;

/**
 * The landing hero's example run. CSS plays it once on load (each check shows RUN, then PASS
 * with its measured value); "Rerun" remounts the run so the animation plays again. With reduced
 * motion the final state is shown directly.
 */
export function HeroConsole() {
  const [run, setRun] = useState(0);

  return (
    <div className="hero-console" aria-label="Kessetsu agent verification example">
      <div className="console-bar">
        <span /><span /><span />
        <code>rc_low_pass.kess · 1 kHz filter</code>
        <small className="console-bar-tag">Browser · AI · CLI</small>
        <button type="button" className="console-rerun" onClick={() => setRun((value) => value + 1)} aria-label="Run the example checks again">
          <RotateCcw size={11} /> Rerun
        </button>
      </div>
      <div className="requirement-note">
        <small>1. CIRCUIT &amp; TARGET REQUIREMENTS</small>
        <p>First-order RC low-pass filter (R1 = 1 kΩ, C1 = 159.15 nF) · Verify −3 dB cutoff ≈ 1 kHz and −45° phase</p>
      </div>
      <div className="console-run" key={run}>
        <pre>
          <span className="check-row"><span className="prompt">$</span> <span className="typed" style={{ '--chars': command.length } as CSSProperties}>{command}</span></span>
          {checks.map(([label, value, limit], index) => (
            <span className="check-row" style={step(index)} key={label}>
              <span className="muted">check 0{index + 1}</span>{'  '}
              <span className="check-state"><span className="check-run">RUN </span><span className="pass">PASS</span></span>{'  '}
              {label}<span className="check-value">{value}</span><span className="muted">{limit}</span>
            </span>
          ))}
        </pre>
        <div className="console-artifacts">
          <span style={step(0)}>Connections: 0 warnings</span>
          <span style={step(1)}>Auto-Schematic: SVG / PNG</span>
          <span style={step(2)}>Exports: KiCad · LTspice · SPICE · BOM</span>
        </div>
        <div className="console-result">
          <span><Check size={15} /> 3 / 3 engineering requirements passed</span>
          <small>Ngspice verified · Ready to export</small>
        </div>
      </div>
    </div>
  );
}
