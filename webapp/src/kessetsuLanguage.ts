import type { languages } from 'monaco-editor';
import {
  BUILTIN_MODELS,
  COMPONENT_TYPES,
  PIN_MAP,
  extractDeclarations,
  extractNets,
  getAssertSignalCompletions,
  getConnectPinCompletions,
  getInitialCompletions,
  getModelCompletions,
  getPinCompletions,
  type KessetsuCompletion,
} from './CompletionEngine';

export type { KessetsuCompletion };
export {
  BUILTIN_MODELS,
  COMPONENT_TYPES,
  PIN_MAP,
  extractDeclarations,
  extractNets,
  getAssertSignalCompletions,
  getConnectPinCompletions,
  getInitialCompletions,
  getModelCompletions,
  getPinCompletions,
};

export const componentTypes = [
  'source',
  'current_source',
  'resistor',
  'capacitor',
  'inductor',
  'diode',
  'transistor',
  'mosfet',
  'jfet',
  'opamp',
  'vcvs',
  'vccs',
  'ccvs',
  'cccs',
  'switch',
  'device',
] as const;

export type ComponentType = (typeof componentTypes)[number];

export const topLevelCompletions: readonly KessetsuCompletion[] = [
  { label: 'param', detail: 'Declare a typed quantity in the root or module scope; use {name} in numeric component, waveform, analysis and inline-assertion fields.', insertText: 'param ${1:supply}: ${2|V,A,Ohm,F,H,Hz,s,W,S,ratio,percent,deg|} = ${3:12V}' },
  { label: 'net', detail: 'Declare a named electrical net.', insertText: 'net ${1:GND}' },
  { label: 'initial', detail: 'Set a transient initial node voltage (.ic): initial V(NET) = 0V.', insertText: 'initial V(${1:OUT}) = ${2:0V}' },
  { label: 'source', detail: 'Declare an independent voltage source.', insertText: 'source ${1:VIN} ${2:5V}' },
  { label: 'current_source', detail: 'Declare an independent current source.', insertText: 'current_source ${1:I1} ${2:1mA}' },
  { label: 'resistor', detail: 'Declare a two-terminal resistor.', insertText: 'resistor ${1:R1} ${2:1k}' },
  { label: 'capacitor', detail: 'Declare a two-terminal capacitor.', insertText: 'capacitor ${1:C1} ${2:100nF}' },
  { label: 'inductor', detail: 'Declare a two-terminal inductor.', insertText: 'inductor ${1:L1} ${2:10mH}' },
  { label: 'vcvs', detail: 'Voltage-controlled voltage source (SPICE E). Pins: p_out, n_out, ctrl_p, ctrl_n.', documentation: 'Voltage-controlled voltage source (SPICE E). Pins: p_out, n_out, ctrl_p, ctrl_n.', insertText: 'vcvs ${1:E1} ${2:1}' },
  { label: 'vccs', detail: 'Voltage-controlled current source (SPICE G, in S/mS). Pins: p_out, n_out, ctrl_p, ctrl_n.', documentation: 'Voltage-controlled current source (SPICE G, in S/mS). Pins: p_out, n_out, ctrl_p, ctrl_n.', insertText: 'vccs ${1:G1} ${2:1mS}' },
  { label: 'ccvs', detail: 'Current-controlled voltage source (SPICE H, in Ohm/kOhm). Pins: p_out, n_out, ctrl_p, ctrl_n.', documentation: 'Current-controlled voltage source (SPICE H, in Ohm/kOhm). Pins: p_out, n_out, ctrl_p, ctrl_n.', insertText: 'ccvs ${1:H1} ${2:1kOhm}' },
  { label: 'cccs', detail: 'Current-controlled current source (SPICE F). Pins: p_out, n_out, ctrl_p, ctrl_n.', documentation: 'Current-controlled current source (SPICE F). Pins: p_out, n_out, ctrl_p, ctrl_n.', insertText: 'cccs ${1:F1} ${2:1}' },
  { label: 'diode', detail: 'Declare a diode with an optional typed model.', insertText: 'diode ${1:D1} ${2:1N4148}' },
  { label: 'transistor', detail: 'Declare a BJT; an optional polarity hint must match its model.', insertText: 'transistor ${1:Q1} ${2:npn} ${3:2N3904}' },
  { label: 'mosfet', detail: 'Declare a MOSFET; polarity is determined by its model.', insertText: 'mosfet ${1:M1} ${2:IRF540}' },
  { label: 'jfet', detail: 'Declare a JFET; polarity is determined by its model.', insertText: 'jfet ${1:J1} ${2:2N5457}' },
  { label: 'opamp', detail: 'Declare a five-pin typed op-amp.', insertText: 'opamp ${1:U1} ${2:KESSETSU_OPAMP_V1}' },
  { label: 'switch', detail: 'Voltage-controlled switch (SPICE S). Pins: p1, p2, ctrl_p, ctrl_n.', documentation: 'Voltage-controlled switch (SPICE S). Pins: p1, p2, ctrl_p, ctrl_n.', insertText: 'switch ${1:S1} ${2:KESSETSU_SW_V1}' },
  { label: 'part', detail: 'Attach physical identity, handoff data and optional condition-qualified provided limits without changing the simulation model.', insertText: 'part ${1:R1} manufacturer="${2:manufacturer}" mpn="${3:part number}" ${4:average_dissipation_limit="0.1W" average_dissipation_conditions="Ambient and derating conditions"}' },
  { label: 'connect', detail: 'Connect one or more canonical pins to a pin or named net.', insertText: 'connect ${1:VIN.plus} to ${2:IN}' },
  { label: 'couple', detail: 'Mutual coupling between two or more inductors: couple <name> <L1> <L2> ... <factor>.', insertText: 'couple ${1:K1} ${2:L1} ${3:L2} ${4:0.99}' },
  { label: 'simulate', detail: 'Add an OP, transient, AC, or DC analysis.', insertText: 'simulate ${1|op,tran,ac,dc|}' },
  { label: 'assert', detail: 'Add a design-owned engineering check; threshold and supported numeric metric arguments accept {expression}. Independent .kessreq limits stay literal.', insertText: 'assert ${1:peak}(${2:V(OUT)}) ${3:<} ${4:5V}' },
  { label: 'model_include', detail: 'Resolve an exact Kessetsu model package version.', insertText: 'model_include ${1:kessetsu_analog} ${2:1.0.0}' },
  { label: 'model', detail: 'Declare an allowlisted typed diode, BJT, MOSFET, JFET, or switch model.', insertText: 'model ${1|diode,bjt,mosfet,jfet,switch|} ${2:ModelName} ${3:version=1.0.0} ${4:license=MIT}' },
  { label: 'subcircuit', detail: 'Declare a safe parameterized op-amp subcircuit.', insertText: 'subcircuit opamp ${1:SafeOp} (in_p,in_n,vcc,vee,out) version=${2:1.0.0} license=${3:MIT} gain=${4:100k} bandwidth=${5:2MHz}' },
  { label: 'external_subcircuit', detail: 'Bind an exact local subcircuit by hash; optionally expose existing header parameters through a typed allowlist.', insertText: 'external_subcircuit opamp ${1:OPA197} (in_p,in_n,vcc,vee,out) file="${2:models/model.lib}" entry=${3:OPA197} sha256=${4:64_hex_digest} version="${5:version}" license="${6:vendor terms}" source="${7:source URL}" simulator=${8|ngspice,ngspice_ps|} redistribution=${9|prohibited,permitted|}' },
  { label: 'module', detail: 'Define reusable topology that is flattened before Circuit IR.', insertText: 'module ${1:divider}(${2:input},${3:output}) {\n\t${4:// declarations and connections}\n}' },
  { label: 'use', detail: 'Instantiate a declared module with independent defaults; optional named overrides: use RC X(cutoff=500Hz). Braced overrides use caller parameters.', insertText: 'use ${1:module_name} ${2:instance_name}' },
] as const;

export const analysisCompletions: readonly KessetsuCompletion[] = [
  { label: 'op', detail: 'DC operating point.', insertText: 'op' },
  { label: 'tran', detail: 'Transient analysis: step and stop time; both accept {expression} in seconds.', insertText: 'tran ${1:10us} ${2:5ms}' },
  { label: 'ac', detail: 'AC analysis: scale, points, start, and stop frequency. Numeric fields accept {expression}; points must resolve to a positive integer.', insertText: 'ac ${1|dec,oct,lin|} ${2:30} ${3:10Hz} ${4:10MHz}' },
  { label: 'dc', detail: 'Sweep one independent source. Start, stop and step accept {expression} in the source unit; the source name is literal.', insertText: 'dc ${1:VIN} ${2:-1V} ${3:1V} ${4:10mV}' },
] as const;

export const metricCompletions: readonly KessetsuCompletion[] = [
  { label: 'value', detail: 'Final scalar or series sample.', insertText: 'value(${1:V(OUT)}) ${2:>} ${3:0V}' },
  { label: 'min', detail: 'Signed minimum, optionally within a transient window.', insertText: 'min(${1:V(OUT)}) ${2:>} ${3:-5V}' },
  { label: 'max', detail: 'Signed maximum, optionally within a transient window.', insertText: 'max(${1:V(OUT)}) ${2:<} ${3:5V}' },
  { label: 'peak', detail: 'Absolute peak, optionally within a transient window.', insertText: 'peak(${1:V(OUT)}) ${2:<} ${3:5V}' },
  { label: 'pk2pk', detail: 'Peak-to-peak swing (max - min), optionally within a transient window.', insertText: 'pk2pk(${1:V(OUT)}) ${2:>} ${3:1V}' },
  { label: 'p2p', detail: 'Alias of pk2pk.', insertText: 'p2p(${1:V(OUT)}) ${2:>} ${3:1V}' },
  { label: 'vpp', detail: 'Alias of pk2pk.', insertText: 'vpp(${1:V(OUT)}) ${2:>} ${3:1V}' },
  { label: 'average', detail: 'Arithmetic mean, optionally within a transient window.', insertText: 'average(${1:V(OUT)}) ${2:<} ${3:1V}' },
  { label: 'avg', detail: 'Alias of average.', insertText: 'avg(${1:V(OUT)}) ${2:<} ${3:1V}' },
  { label: 'rms', detail: 'Root mean square, optionally within a transient window.', insertText: 'rms(${1:V(OUT)},${2:2ms},${3:10ms}) ${4:>} ${5:1V}' },
  { label: 'gain', detail: 'Output-to-input RMS or complex AC magnitude ratio.', insertText: 'gain(${1:V(OUT)},${2:V(IN)}) ${3:>} ${4:1}' },
  { label: 'gain_at', detail: 'AC magnitude ratio at an exact frequency; interpolates along log frequency without extrapolation.', insertText: 'gain_at(${1:V(OUT)},${2:V(IN)},${3:1kHz}) ${4:>} ${5:1}' },
  { label: 'lower_cutoff', detail: 'Lower half-power edge of the band around an optional reference frequency. Multiple bands require a reference.', insertText: 'lower_cutoff(${1:V(OUT)},${2:V(IN)},${3:1kHz}) ${4:<} ${5:20Hz}' },
  { label: 'upper_cutoff', detail: 'Upper half-power edge of the band around an optional reference frequency. Multiple bands require a reference.', insertText: 'upper_cutoff(${1:V(OUT)},${2:V(IN)},${3:1kHz}) ${4:>} ${5:20kHz}' },
  { label: 'bandwidth', detail: 'Low-pass -3 dB bandwidth.', insertText: 'bandwidth(${1:V(OUT)},${2:V(IN)}) ${3:>} ${4:10kHz}' },
  { label: 'cutoff', detail: 'Alias of low-pass bandwidth.', insertText: 'cutoff(${1:V(OUT)},${2:V(IN)}) ${3:<} ${4:100kHz}' },
  { label: 'frequency', detail: 'Dominant transient frequency.', insertText: 'frequency(${1:V(OUT)}) ${2:>} ${3:990Hz}' },
  { label: 'freq', detail: 'Alias of frequency.', insertText: 'freq(${1:V(OUT)}) ${2:>} ${3:990Hz}' },
  { label: 'period', detail: 'Dominant transient waveform period.', insertText: 'period(${1:V(OUT)}) ${2:>} ${3:1ms}' },
  { label: 'duty_cycle', detail: 'Transient pulse duty cycle percentage above midpoint.', insertText: 'duty_cycle(${1:V(OUT)}) ${2:>} ${3:45%}' },
  { label: 'duty', detail: 'Alias of duty_cycle.', insertText: 'duty(${1:V(OUT)}) ${2:>} ${3:45%}' },
  { label: 'phase', detail: 'Output/input AC phase at a frequency.', insertText: 'phase(${1:V(OUT)},${2:V(IN)},${3:1kHz}) ${4:>} ${5:-46deg}' },
  { label: 'output_power', detail: 'Load RMS power, optionally within a transient window.', insertText: 'output_power(${1:V(OUT)},${2:RL},${3:2ms},${4:10ms}) ${5:>} ${6:1W}' },
  { label: 'dissipation', detail: 'Positive device dissipation, optionally within a transient window.', insertText: 'dissipation(${1:Q1},${2:2ms},${3:10ms}) ${4:<} ${5:1W}' },
  { label: 'efficiency', detail: 'Output power divided by supply input power.', insertText: 'efficiency(${1:V(OUT)},${2:RL},${3:V(VCC)},${4:I(VP)},${5:V(VEE)},${6:I(VN)},${7:2ms},${8:10ms}) ${9:>} ${10:50%}' },
  { label: 'impedance', detail: 'AC |V/I| at a frequency using a source branch current (input or output impedance).', insertText: 'impedance(${1:V(IN)},${2:I(VIN)},${3:1kHz}) ${4:>} ${5:10k}' },
  { label: 'supply_power', detail: 'Total power delivered by one or two supplies (transient average or operating point).', insertText: 'supply_power(${1:V(VCC)},${2:I(VP)},${3:V(VEE)},${4:I(VN)}) ${5:<} ${6:10W}' },
  { label: 'thd', detail: 'Windowed total harmonic distortion.', insertText: 'thd(${1:V(OUT)},${2:1kHz},${3:2ms},${4:10ms},${5:hann}) ${6:<} ${7:3%}' },
  { label: 'clipping', detail: 'Fraction of samples outside lower and upper limits.', insertText: 'clipping(${1:V(OUT)},${2:-10V},${3:10V}) ${4:<} ${5:0.1%}' },
  { label: 'rise_time', detail: 'First directed low-to-high transition within an explicit transient window.', insertText: 'rise_time(${1:V(OUT)},${2:0.1V},${3:0.9V},${4:0ms},${5:10ms}) ${6:<} ${7:3ms}' },
  { label: 'fall_time', detail: 'First directed high-to-low transition within an explicit transient window.', insertText: 'fall_time(${1:V(OUT)},${2:0.1V},${3:0.9V},${4:0ms},${5:10ms}) ${6:<} ${7:3ms}' },
  { label: 'settling_time', detail: 'Last re-entry into target ± voltage tolerance, relative to window start.', insertText: 'settling_time(${1:V(OUT)},${2:1V},${3:20mV},${4:0ms},${5:10ms}) ${6:<} ${7:6ms}' },
  { label: 'overshoot', detail: 'Directional excess past a target, as a percentage of the declared step.', insertText: 'overshoot(${1:V(OUT)},${2:0V},${3:1V},${4:0ms},${5:10ms}) ${6:<} ${7:5%}' },
  { label: 'energy', detail: 'Signed integrated voltage × current over an explicit transient window.', insertText: 'energy(${1:V(OUT)},${2:I(RL)},${3:0ms},${4:10ms}) ${5:<} ${6:1mJ}' },
] as const;

export const waveformCompletions: readonly KessetsuCompletion[] = [
  { label: 'DC value', detail: 'Constant source value.', insertText: '${1:5V}' },
  { label: 'ac', detail: 'Small-signal AC amplitude.', insertText: 'ac(${1:1V})' },
  { label: 'sine', detail: 'Sine offset, amplitude, and frequency.', insertText: 'sine(${1:0V},${2:1V},${3:1kHz})' },
  { label: 'sine_ac', detail: 'Sine transient plus small-signal AC amplitude.', insertText: 'sine_ac(${1:0V},${2:1V},${3:1kHz},${4:1V})' },
  { label: 'pulse', detail: 'Pulse low, high, delay, rise, fall, width, and period.', insertText: 'pulse(${1:0V},${2:5V},${3:0s},${4:1us},${5:1us},${6:500us},${7:1ms})' },
  { label: 'exp', detail: 'Exponential waveform: exp(v1, v2, td1, tau1, td2, tau2).', insertText: 'exp(${1:0V},${2:5V},${3:0s},${4:1ms},${5:5ms},${6:2ms})' },
  { label: 'pwl', detail: 'Piecewise-linear time/value pairs.', insertText: 'pwl(${1:0s},${2:0V},${3:1ms},${4:5V})' },
] as const;

const hoverEntries = [
  ...topLevelCompletions,
  ...analysisCompletions,
  ...metricCompletions,
  ...waveformCompletions.filter((item) => item.label !== 'DC value'),
  { label: 'dec', detail: 'Logarithmic AC points per decade.' },
  { label: 'oct', detail: 'Logarithmic AC points per octave.' },
  { label: 'lin', detail: 'Linearly spaced AC points.' },
  { label: 'npn', detail: 'NPN BJT polarity hint or typed model polarity.' },
  { label: 'pnp', detail: 'PNP BJT polarity hint or typed model polarity.' },
  { label: 'nmos', detail: 'NMOS polarity for a typed MOSFET model declaration.' },
  { label: 'pmos', detail: 'PMOS polarity for a typed MOSFET model declaration.' },
  { label: 'njf', detail: 'NJF polarity for a typed JFET model declaration.' },
  { label: 'pjf', detail: 'PJF polarity for a typed JFET model declaration.' },
  ...BUILTIN_MODELS.map((m) => ({ label: m.name, detail: `${m.detail} (${m.kind})` })),
] as const;

export const hoverDocumentation = new Map<string, string>();
for (const item of hoverEntries) {
  const existing = hoverDocumentation.get(item.label);
  hoverDocumentation.set(item.label, existing ? `${existing}\n\n${item.detail}` : item.detail);
}

export const kessetsuLanguageDefinition: languages.IMonarchLanguage = {
  tokenizer: {
    root: [
      [/\/\/.*$/, 'comment'],
      [/"(?:[^"\\]|\\.)*"/, 'string'],
      [/\b(param|net|initial|connect|couple|part|to|as|simulate|assert|model|model_include|subcircuit|external_subcircuit|module|use)\b/, 'keyword'],
      // Bench-only line: dut <Module> [allow|forbid|only kinds]
      [/^\s*dut\b/, 'keyword'],
      [new RegExp(`\\b(${componentTypes.join('|')})\\b`), 'type'],
      [/\b(op|tran|ac|dc|dec|oct|lin|uic|hann|sine|sine_ac|pulse|exp|pwl)\b/, 'keyword.control'],
      [/\b(value|min|max|peak|pk2pk|p2p|vpp|average|avg|rms|gain|gain_at|lower_cutoff|upper_cutoff|bandwidth|cutoff|frequency|freq|period|duty_cycle|duty|phase|output_power|efficiency|impedance|supply_power|thd|clipping|dissipation|rise_time|fall_time|settling_time|overshoot|energy)\b/, 'function'],
      [/-?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?(?:T|G|meg|M|k|m|u|µ|n|p)?(?:V|A|Ohm|F|H|Hz|s|S|W|J|deg|%)?\b/i, 'number'],
      [/[A-Za-z_][A-Za-z0-9_]*/, 'identifier'],
      [/[(){},.:]/, 'delimiter'],
      [/(?:<=|>=|==|<|>|[=+*/-])/, 'operator'],
    ],
  },
};

export function completionsForLine(lineBeforeCursor: string, fullCode?: string): readonly KessetsuCompletion[] {
  const line = lineBeforeCursor.trimStart();
  if (/^simulate\s+[^\s]*$/i.test(line)) return analysisCompletions;
  if (/^assert\s+[A-Za-z_]*$/i.test(line)) return metricCompletions;
  const assertSignal = getAssertSignalCompletions(lineBeforeCursor, fullCode);
  if (assertSignal) return assertSignal;
  const initialCompletions = getInitialCompletions(lineBeforeCursor, fullCode);
  if (initialCompletions) return initialCompletions;
  const modelCompletions = getModelCompletions(lineBeforeCursor);
  if (modelCompletions) return modelCompletions;
  if (/^(?:source|current_source)\s+[A-Za-z_][A-Za-z0-9_]*\s+[^\s]*$/i.test(line)) {
    return waveformCompletions;
  }
  if (fullCode) {
    const pinCompletions = getConnectPinCompletions(lineBeforeCursor, fullCode);
    if (pinCompletions) return pinCompletions;
  }
  return topLevelCompletions;
}
