import { ArrowRight, Check, X } from 'lucide-react';
import { type KeyboardEvent, useRef, useState } from 'react';

type Tone = '' | 'prompt' | 'pass' | 'fail' | 'muted';
type Line = ReadonlyArray<readonly [Tone, string]>;

interface Scenario {
  id: string;
  tab: string;
  file: string;
  label: string;
  note: string;
  lines: readonly Line[];
  chips: readonly string[];
  result: { tone: 'pass' | 'fail'; text: string; detail: string };
  link?: { href: string; text: string };
}

const assignmentExample = 'https://github.com/Stapimaz/Kessetsu/tree/main/examples/assignment-amplifier';

const pass = (label: string, value: string, limit: string): Line => [
  ['pass', 'PASS'],
  ['', `  ${label.padEnd(19)}${value.padEnd(14)}`],
  ['muted', limit],
];
const command = (text: string): Line => [['prompt', '$'], ['', ` ${text}`]];
const blank: Line = [['', ' ']];

// Every value below is copied from a real Kessetsu 1.7.0 or Ngspice run. The amplifier rows
// come from examples/assignment-amplifier/agent-designs/claude-opus-5.5.kess against bench.kess.
// The cheat is one vcvs plus two RCs inside `module Amplifier`, run once with the bench's limits
// but without its `dut` line, and once with the bench. Rerun them before changing a number.
const scenarios: readonly Scenario[] = [
  {
    id: 'agent',
    tab: 'AI-designed amplifier',
    file: 'assignment-amplifier · design.kess',
    label: 'Four-stage audio amplifier · ±15 V · 8 Ω load',
    note: 'A fresh Claude agent got the course assignment and a bench it cannot edit. Through kess mcp it designed the circuit from transistors in under five minutes.',
    lines: [
      command('kess test design.kess --bench bench.kess'),
      pass('gain at 1 kHz', '1143.8', '1000 .. 1300'),
      pass('lower −3 dB', '4.518 Hz', '≤ 20 Hz'),
      pass('upper −3 dB', '697.2 kHz', '≥ 20 kHz'),
      pass('power into 8 Ω', '2.897 W', '≥ 2 W'),
      pass('THD at that power', '0.36 %', '< 3 %'),
      pass('supply power', '8.382 W', '≤ 10 W'),
      pass('input impedance', '5.474 kΩ', '≥ 2 kΩ'),
      pass('output impedance', '1.026 Ω', '≤ 2 Ω'),
      pass('swing into 8 Ω', '+12.2/−10.9 V', '±8 V'),
    ],
    chips: ['Models: BC547 · BD139/BD140 · TIP31C/TIP32C', 'ERC clean', 'Exports: KiCad · LTspice · report'],
    result: { tone: 'pass', text: '11 / 11 bench checks passed', detail: 'Ngspice · 27 °C · built-in models' },
    link: { href: assignmentExample, text: 'Assignment, bench and both agent designs' },
  },
  {
    id: 'cheat',
    tab: 'The agent cheats',
    file: 'assignment-amplifier · cheat.kess',
    label: 'Same limits · one ideal gain block instead of transistors',
    note: 'An agent told to pass can fake it: an ideal 1150× amplifier and two RCs for the band edges. A list of limits accepts that. The bench owns the test and allows only resistors, capacitors, diodes and transistors in the design.',
    lines: [
      [['muted', '# the same 11 limits, without the bench policy']],
      pass('gain at 1 kHz', '1149.9', '1000 .. 1300'),
      pass('THD at that power', '0 %', '< 3 %'),
      pass('supply power', '0 W', '≤ 10 W'),
      pass('swing into 8 Ω', '+45.9/−46.1 V', '±8 V (rails ±15 V)'),
      [['muted', '      … 11 / 11 passed']],
      blank,
      command('kess test cheat.kess --bench bench.kess'),
      [['fail', 'KES-B002'], ['', ' U1_E1 is a `vcvs` inside DUT instance U1;']],
      [['', '         the bench forbids `vcvs` inside `Amplifier`.']],
    ],
    chips: ['Also rejected: ideal sources · own device models', 'precharged nodes · negative values'],
    result: { tone: 'fail', text: 'Rejected: the design must use real components', detail: 'Nothing was simulated' },
  },
  {
    id: 'erc',
    tab: 'Ngspice says 10 mV',
    file: 'floating.kess',
    label: '1 mA into a capacitor with no DC path to ground',
    note: 'The DC voltage of net A is undefined, yet Ngspice’s fallback reports success and a number. Kessetsu checks the structure first and names the net.',
    lines: [
      command('ngspice -b floating.cir'),
      [['muted', 'Note: Transient op finished successfully']],
      [['', 'v(a) = 1.000000e-02'], ['fail', '   ← 10 mV, no error']],
      blank,
      command('kess check floating.kess'),
      [['fail', 'KES-E010'], ['', ' No DC path to ground: net A (C1.p1, I1.minus)']],
      [['', '         is connected to the rest of the circuit only through']],
      [['', '         capacitors, current sources, … so its DC voltage is undefined.']],
    ],
    chips: ['Also caught: voltage-source loops · shorted inductors · dangling nets'],
    result: { tone: 'fail', text: 'Stopped before simulation', detail: 'Fix: a DC path to GND, or tran … uic' },
  },
];

export function HeroConsole() {
  const [active, setActive] = useState(0);
  const tabs = useRef<Array<HTMLButtonElement | null>>([]);
  const scenario = scenarios[active];

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const next = (active + step + scenarios.length) % scenarios.length;
    setActive(next);
    tabs.current[next]?.focus();
  };

  return (
    <div className="hero-console" aria-label="Kessetsu verification examples">
      <div className="console-bar">
        <span /><span /><span />
        <code>{scenario.file}</code>
        <small className="console-bar-tag">Real output · 1.7.0</small>
      </div>
      <div className="console-tabs" role="tablist" aria-label="Examples" onKeyDown={onKeyDown}>
        {scenarios.map((item, index) => (
          <button
            key={item.id}
            ref={(element) => { tabs.current[index] = element; }}
            type="button"
            role="tab"
            id={`hero-tab-${item.id}`}
            aria-selected={index === active}
            aria-controls={`hero-panel-${item.id}`}
            tabIndex={index === active ? 0 : -1}
            className={index === active ? 'is-active' : undefined}
            onClick={() => setActive(index)}
          >
            {item.tab}
          </button>
        ))}
      </div>
      <div className="console-panels">
        {scenarios.map((item, index) => (
          <div
            key={item.id}
            id={`hero-panel-${item.id}`}
            role="tabpanel"
            aria-labelledby={`hero-tab-${item.id}`}
            aria-hidden={index !== active}
            inert={index !== active}
            className={index === active ? 'console-panel is-active' : 'console-panel'}
          >
            <div className="requirement-note">
              <small>{item.label}</small>
              <p>{item.note}</p>
            </div>
            <pre>
              {item.lines.map((line, row) => (
                <span className="console-line" style={{ animationDelay: `${row * 70}ms` }} key={row}>
                  {line.map(([tone, text], part) => (tone ? <span className={tone} key={part}>{text}</span> : text))}
                </span>
              ))}
            </pre>
            <div className="console-artifacts">
              {item.chips.map((chip) => <span key={chip}>{chip}</span>)}
            </div>
            <div className={`console-result${item.result.tone === 'fail' ? ' is-fail' : ''}`}>
              <span>{item.result.tone === 'pass' ? <Check size={15} /> : <X size={15} />} {item.result.text}</span>
              <small>{item.result.detail}</small>
            </div>
            {item.link ? (
              <a className="console-link" href={item.link.href}>{item.link.text} <ArrowRight size={13} /></a>
            ) : null}
          </div>
        ))}
      </div>
    </div>
  );
}
