import { ArrowRight, Download, Share2, Terminal } from 'lucide-react';
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from 'react';
import { countEvent } from '../analytics';
import type { CompileReport, ModelManifest } from '../domain';
import { downloadTextFile, stageToolCircuit } from '../document';
import { encodeShareFragment } from '../share';
import { BrandWordmark } from './BrandWordmark';
import '../landing.css';
import '../tools.css';

const circuitTools = {
  divider: {
    slug: 'voltage-divider', name: 'Loaded voltage divider',
    description: 'Size a divider for the voltage you need with the actual load attached. See loading error, current and resistor dissipation.',
    fields: [
      { key: 'input_voltage', label: 'Input voltage', value: '12V', hint: 'Ideal DC supply, e.g. 12V' },
      { key: 'target_voltage', label: 'Target output voltage', value: '3V', hint: 'Between zero and input voltage' },
      { key: 'lower_resistance', label: 'Lower resistor R2', value: '10k', hint: 'Choose the resistance scale, e.g. 10kΩ' },
      { key: 'load_resistance', label: 'Load resistance RL', value: '10k', hint: 'Leave empty for an open-circuit load', optional: true },
    ],
    formula: 'R1 = (R2 || RL) × (Vin / Vtarget − 1)',
    assumption: 'Nominal linear resistors and an ideal DC source. A resistive load connects OUT to ground. Power values describe dissipation, not the component rating you should buy.',
  },
  rc_lowpass: {
    slug: 'rc-lowpass', name: 'RC low-pass filter',
    description: 'Choose a cutoff frequency and resistor. Calculate the capacitor, select standard values and open a circuit ready for AC simulation.',
    fields: [
      { key: 'cutoff', label: 'Target cutoff frequency', value: '1kHz', hint: 'The −3.01 dB frequency, e.g. 1kHz' },
      { key: 'resistance', label: 'Resistor R1', value: '1k', hint: 'Choose the resistance scale, e.g. 1kΩ' },
    ],
    formula: 'C = 1 / (2π × R × cutoff frequency)',
    assumption: 'Nominal R/C values, ideal voltage source and high-impedance output. Extra source resistance, output loading and component tolerances are not included.',
  },
  non_inverting_opamp: {
    slug: 'non-inverting-opamp', name: 'Non-inverting op-amp',
    description: 'Size feedback resistors for a target voltage gain with KESSETSU_OPAMP_V2. Check rail headroom, bandwidth estimate and open for OP/AC simulation.',
    fields: [
      { key: 'target_gain', label: 'Target gain (V/V)', value: '10', hint: 'Dimensionless gain > 1, e.g. 10' },
      { key: 'input_resistance', label: 'Input resistor R1', value: '10k', hint: 'Grounded feedback divider resistor, e.g. 10kΩ' },
      { key: 'input_voltage', label: 'Input voltage', value: '0.5V', hint: 'Optional DC/peak input voltage (default 0.5V)', optional: true },
      { key: 'supply_voltage', label: 'Supply rail (±V)', value: '15V', hint: 'Optional symmetric rail magnitude > 2V (default 15V)', optional: true },
    ],
    formula: 'R2 = R1 × (gain − 1)  ·  Av = 1 + R2 / R1',
    assumption: 'Uses built-in KESSETSU_OPAMP_V2 (A_OL = 200k, GBW = 1 MHz, Rout = 50 Ω, 1 V rail drop) with symmetric ±Vsupply rails.',
  },
  zener_regulator: {
    slug: 'zener-regulator', name: 'Zener shunt regulator',
    description: 'Calculate series and load resistors for a 3.3 V, 5.1 V or 12 V Zener shunt regulator. Inspect diode bias current, power dissipation and simulate in Ngspice.',
    fields: [
      { key: 'input_voltage', label: 'Input voltage', value: '12V', hint: 'DC supply greater than Vz + 0.5V, e.g. 12V' },
      { key: 'zener_voltage', label: 'Zener voltage', value: '5.1V', hint: 'Built-in models support 3.3V, 5.1V or 12V' },
      { key: 'load_current', label: 'Load current', value: '10mA', hint: 'Target load current > 0, e.g. 10mA' },
      { key: 'zener_knee_current', label: 'Minimum Zener current', value: '5mA', hint: 'Optional minimum diode bias current (default 5mA)', optional: true },
    ],
    formula: 'RS = (Vin − Vz) / (Iload + Iz_min)  ·  RL = Vz / Iload',
    assumption: 'Ideal DC input source and constant nominal Vz using built-in BZX84C3V3, BZX84C5V1 or BZX84C12 diode models. Verify wattage ratings separately.',
  },
} as const;

type ToolId = keyof typeof circuitTools;
type ValueSeries = 'exact' | 'e12' | 'e24';
interface Quantity { value: number; unit: string }
interface ToolResult {
  schema_version: string;
  tool: ToolId;
  name: string;
  inputs: Record<string, Quantity>;
  components: Record<string, Quantity>;
  ideal_components: Record<string, Quantity>;
  results: Record<string, Quantity>;
  equations: string[];
  assumptions: string[];
  source: string;
}
type ToolCalculator = (request: Record<string, unknown>) => ToolResult;

const resultLabels: Record<string, string> = {
  output_voltage: 'Loaded output', unloaded_voltage: 'Unloaded output', target_error: 'Error from target',
  loading_error: 'Change due to load', input_current: 'Supply current', lower_current: 'R2 current',
  load_current: 'Load current', r1_power: 'R1 dissipation', r2_power: 'R2 dissipation',
  load_power: 'Load power', output_resistance: 'Output resistance', cutoff: 'Achieved cutoff', time_constant: 'Time constant',
  achieved_gain: 'Achieved gain', rail_headroom: 'Rail headroom', bandwidth_estimate: 'Estimated −3 dB bandwidth',
  series_current: 'Series resistor current', zener_current: 'Zener diode current',
  rs_power: 'RS dissipation', zener_power: 'Zener dissipation',
};

function displayQuantity({ value, unit }: Quantity): string {
  const symbols: Record<string, string> = { Ohm: 'Ω', Farad: 'F', Hertz: 'Hz', Volt: 'V', Ampere: 'A', Watt: 'W', Second: 's', Percent: '%' };
  if (unit === 'Percent') return `${Number(value.toPrecision(5))} %`;
  if (unit === 'Ratio') return `${Number(value.toPrecision(6))} V/V`;
  const exponent = value === 0 ? 0 : Math.floor(Math.log10(Math.abs(value)) / 3) * 3;
  const prefixes: Record<number, string> = { '-12': 'p', '-9': 'n', '-6': 'µ', '-3': 'm', 0: '', 3: 'k', 6: 'M', 9: 'G' };
  return exponent in prefixes
    ? `${Number((value / 10 ** exponent).toPrecision(6))} ${prefixes[exponent]}${symbols[unit] ?? unit}`
    : `${value.toExponential(4)} ${symbols[unit] ?? unit}`;
}

function buildToolRequest(toolId: ToolId, values: Record<string, string>, series: ValueSeries): Record<string, unknown> {
  const request: Record<string, unknown> = { tool: toolId, ...values, preferred_values: series };
  for (const field of circuitTools[toolId].fields) {
    if ('optional' in field && field.optional && !values[field.key]?.trim()) {
      delete request[field.key];
    }
  }
  return request;
}

function formatCliCommand(toolId: ToolId, inputs: Record<string, string>, series: ValueSeries): string {
  switch (toolId) {
    case 'divider':
      return `kess tool divider --vin "${inputs.input_voltage}" --target "${inputs.target_voltage}" --lower "${inputs.lower_resistance}"${inputs.load_resistance?.trim() ? ` --load "${inputs.load_resistance}"` : ''} --values ${series} --output divider.kess`;
    case 'rc_lowpass':
      return `kess tool rc-lowpass --cutoff "${inputs.cutoff}" --resistance "${inputs.resistance}" --values ${series} --output rc-lowpass.kess`;
    case 'non_inverting_opamp':
      return `kess tool non-inverting-opamp --gain "${inputs.target_gain}" --r1 "${inputs.input_resistance}"${inputs.input_voltage?.trim() ? ` --vin "${inputs.input_voltage}"` : ''}${inputs.supply_voltage?.trim() ? ` --supply "${inputs.supply_voltage}"` : ''} --values ${series} --output non-inverting-opamp.kess`;
    case 'zener_regulator':
      return `kess tool zener-regulator --vin "${inputs.input_voltage}" --vz "${inputs.zener_voltage}" --iload "${inputs.load_current}"${inputs.zener_knee_current?.trim() ? ` --iz-min "${inputs.zener_knee_current}"` : ''} --values ${series} --output zener-regulator.kess`;
  }
}

function ToolsShell({ children }: { children: ReactNode }) {
  return <main className="landing-page tools-page">
    <header className="landing-header">
      <a className="landing-wordmark" href={import.meta.env.BASE_URL} aria-label="Kessetsu home"><BrandWordmark /></a>
      <nav className="landing-nav" aria-label="Circuit tools navigation">
        <a href={`${import.meta.env.BASE_URL}tools/`}>Calculators</a>
        <a href={`${import.meta.env.BASE_URL}docs/`}>Docs</a>
        <a href="https://github.com/Stapimaz/Kessetsu" target="_blank" rel="noreferrer">GitHub</a>
      </nav>
      <a className="button button-compact button-secondary" href={`${import.meta.env.BASE_URL}#editor`}>Open Web Hub <ArrowRight size={15} /></a>
    </header>
    <div className="tools-content">{children}</div>
    <footer className="landing-footer tools-footer">
      <span>Kessetsu Calculators</span>
      <nav aria-label="Calculators footer navigation">
        <a href={`${import.meta.env.BASE_URL}#editor`}>Web Hub</a>
        <a href={`${import.meta.env.BASE_URL}docs/`}>Docs</a>
        <a href={`${import.meta.env.BASE_URL}install/`}>CLI &amp; MCP</a>
        <a href="https://github.com/Stapimaz/Kessetsu">GitHub</a>
      </nav>
    </footer>
  </main>;
}

export function CircuitToolsIndex() {
  useEffect(() => { document.title = 'Circuit tools — Kessetsu'; }, []);
  return <ToolsShell>
    <div className="tools-heading">
      <p className="eyebrow">Calculators</p>
      <h1>Circuit calculators</h1>
      <p>Quick-sizing calculators for common building blocks. Select E12/E24 standard values and open the generated <code>.kess</code> circuit directly in the Web Hub.</p>
    </div>
    <div className="tool-cards">{Object.entries(circuitTools).map(([id, tool]) =>
      <a className="tool-card" key={id} href={`${import.meta.env.BASE_URL}tools/${tool.slug}/`}>
        <h2>{tool.name}</h2><p>{tool.description}</p><span>Open calculator <ArrowRight size={15} /></span>
      </a>)}</div>
  </ToolsShell>;
}

export function CircuitToolsPage({ toolId }: { toolId: ToolId }) {
  const definition = circuitTools[toolId];
  const [inputs, setInputs] = useState<Record<string, string>>(() => Object.fromEntries(definition.fields.map((field) => [field.key, field.value])));
  const [series, setSeries] = useState<ValueSeries>('e24');
  const [calculator, setCalculator] = useState<ToolCalculator | null>(null);
  const [result, setResult] = useState<ToolResult | null>(null);
  const [resultSeries, setResultSeries] = useState<ValueSeries>('e24');
  const [previewSvg, setPreviewSvg] = useState('');
  const [stale, setStale] = useState(false);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [shareNotice, setShareNotice] = useState('');
  const coreRef = useRef<{
    schemaVersion: string;
    compile(source: string): { manifest: ModelManifest | null; svg: string };
  } | null>(null);

  useEffect(() => {
    document.title = `${definition.name} — Kessetsu`;
    let mounted = true;
    void import('kessetsu-core').then(async (core) => {
      await core.default();
      if (!mounted) return;
      const compile = (source: string) => {
        const compiled = core.compile_kessetsu_with_resources(source, {}) as CompileReport;
        return {
          manifest: compiled.ir?.model_manifest ?? null,
          svg: compiled.schematic?.connectivity.verified && compiled.schematic_svg ? compiled.schematic_svg : '',
        };
      };
      coreRef.current = {
        schemaVersion: core.compile_schema_version(),
        compile,
      };
      const runCalc: ToolCalculator = (request: Record<string, unknown>) => core.calculate_circuit_tool(request) as ToolResult;
      setCalculator(() => runCalc);
      try {
        const defaultInputs = Object.fromEntries(definition.fields.map((field) => [field.key, field.value]));
        const request = buildToolRequest(toolId, defaultInputs, 'e24');
        const initialCalculation = runCalc(request);
        if (initialCalculation.schema_version === 'kessetsu.tool.v1') {
          setResult(initialCalculation);
          setResultSeries('e24');
          setPreviewSvg(compile(initialCalculation.source).svg);
        }
      } catch { /* Initial preview calculation is optional; manual Calculate still reports any error. */ }
    }).catch((cause: unknown) => mounted && setError(`Could not load the calculation engine: ${String(cause)}`));
    return () => { mounted = false; };
  }, [definition, toolId]);

  const calculate = (event: FormEvent) => {
    event.preventDefault();
    if (!calculator) return;
    try {
      const request = buildToolRequest(toolId, inputs, series);
      const calculation = calculator(request);
      if (calculation.schema_version !== 'kessetsu.tool.v1') throw new Error('Unsupported calculation contract');
      setResult(calculation);
      setResultSeries(series);
      setPreviewSvg(coreRef.current ? coreRef.current.compile(calculation.source).svg : '');
      setStale(false);
      setError('');
      setNotice('');
      setShareNotice('');
    } catch (cause: unknown) {
      setResult(null);
      setPreviewSvg('');
      setStale(false);
      setError(String(cause));
    }
  };
  const openInEditor = () => {
    if (!result || stale) return;
    try {
      stageToolCircuit(result.name, result.source);
      globalThis.location.assign(`${import.meta.env.BASE_URL}#editor`);
    } catch {
      setError('Browser storage is unavailable. Download the .kess source and open it in the editor instead.');
    }
  };
  const copyShareLink = async () => {
    if (!result || stale || !coreRef.current) return;
    try {
      const { manifest } = coreRef.current.compile(result.source);
      const fragment = await encodeShareFragment(result.source, coreRef.current.schemaVersion, manifest, result.name);
      const shareUrl = new URL(import.meta.env.BASE_URL || '/', globalThis.location.href);
      shareUrl.hash = fragment.slice(1);
      await navigator.clipboard.writeText(shareUrl.href);
      countEvent('share-copied');
      setShareNotice('Share link copied.');
    } catch {
      setShareNotice('Could not copy link automatically. Open in editor to share.');
    }
  };
  const cliCommand = formatCliCommand(toolId, inputs, series);

  return <ToolsShell>
    <a className="text-link tools-back-link" href={`${import.meta.env.BASE_URL}tools/`}>← All calculators</a>
    <div className="tools-heading">
      <h1>{definition.name}</h1><p>{definition.description}</p>
    </div>
    <div className="tool-layout">
      <form className="tool-inputs" onSubmit={calculate}>
        <h2>Design inputs</h2>
        {definition.fields.map((field) => <label className="tool-field" key={field.key}>
          <span>{field.label}</span>
          <input type="text" aria-label={field.label} value={inputs[field.key]} required={!('optional' in field && field.optional)}
            spellCheck={false} aria-describedby={`${field.key}-hint`} onChange={(event) => {
              setInputs((current) => ({ ...current, [field.key]: event.target.value }));
              if (result) setStale(true);
              setError(''); setNotice(''); setShareNotice('');
            }} />
          <small id={`${field.key}-hint`}>{field.hint}</small>
        </label>)}
        <label className="tool-field"><span>Component values</span>
          <select aria-label="Component values" value={series} onChange={(event) => {
            setSeries(event.target.value as ValueSeries);
            if (result) setStale(true);
            setError(''); setShareNotice('');
          }}>
            <option value="e24">E24 standard values</option><option value="e12">E12 standard values</option><option value="exact">Exact calculated values</option>
          </select><small>Nearest nominal values. This does not apply component tolerances.</small>
        </label>
        <button className="button button-primary" type="submit" disabled={!calculator}>{calculator ? 'Calculate circuit' : 'Loading Core…'}</button>
        {error && <p className="tool-error" role="alert">{error}</p>}
      </form>
      <section className="tool-output" aria-label="Calculation results" aria-live="polite">
        <h2>{result ? 'Your circuit' : 'From calculation to circuit'}</h2>
        {!result && <p className="tool-empty">Enter your inputs and calculate to see selected components, achieved results and editable circuit source.</p>}
        {result && <>
          {stale && (
            <p className="tool-stale-banner" role="status">
              Values changed — click <strong>Calculate circuit</strong> to update.
            </p>
          )}
          <div className={`tool-result-body${stale ? ' is-stale' : ''}`}>
            <p className="tool-result-kind">Nominal analytical result · {resultSeries === 'exact' ? 'Exact values' : resultSeries.toUpperCase()}</p>
            {previewSvg && (
              <div
                className="tool-schematic-preview"
                aria-label="Generated schematic preview"
                dangerouslySetInnerHTML={{ __html: previewSvg }}
              />
            )}
            <div className="tool-components">{Object.entries(result.components).map(([name, value]) =>
              <div key={name}><span>{name}</span><strong>{displayQuantity(value)}</strong>
                {result.ideal_components[name] && <small>Ideal: {displayQuantity(result.ideal_components[name])}</small>}
              </div>)}</div>
            <dl className="tool-measurements">{Object.keys(resultLabels).filter((name) => name in result.results).map((name) =>
              <div key={name}><dt>{resultLabels[name]}</dt><dd>{displayQuantity(result.results[name])}</dd></div>)}</dl>
            <div className="tool-actions">
              <button className="button button-primary" type="button" disabled={stale} onClick={openInEditor}>Open in editor <ArrowRight size={16} /></button>
              <button className="button button-secondary" type="button" disabled={stale} onClick={() => downloadTextFile(result.source, `${definition.slug}.kess`)}><Download size={16} /> Download .kess</button>
              <button className="button button-secondary" type="button" disabled={stale} onClick={() => void copyShareLink()}><Share2 size={16} /> Copy share link</button>
              {shareNotice && <span className="tool-notice" role="status">{shareNotice}</span>}
            </div>
            <p className="tool-caption">Your previous browser circuit is retained under File → Restore previous circuit.</p>
            <details className="tool-source"><summary>Generated circuit source</summary><pre>{result.source}</pre></details>
          </div>
        </>}
      </section>
    </div>
    <div className="tool-meta-grid">
      <section className="tool-explanation"><h2>How this calculation works</h2>
        <code>{definition.formula}</code>
        {result ? <ul>{result.assumptions.map((assumption) => <li key={assumption}>{assumption}</li>)}</ul> : <p>{definition.assumption}</p>}
      </section>
      <section className="tool-cli"><h2><Terminal size={18} /> Use the same tool locally</h2>
        <p>Use Kessetsu CLI 1.6.0 or newer. Add <code>--format json</code> for an AI agent.
          {' '}<a href={`${import.meta.env.BASE_URL}install/`}>Install or update the CLI</a>.</p>
        <pre>{cliCommand}</pre>
        <button className="button button-compact button-secondary" onClick={() => {
          void navigator.clipboard.writeText(cliCommand).then(() => setNotice('Command copied.')).catch(() => setNotice('Select the command above and copy it manually.'));
        }}>Copy command</button><span className="tool-notice" role="status">{notice}</span>
      </section>
    </div>
  </ToolsShell>;
}
