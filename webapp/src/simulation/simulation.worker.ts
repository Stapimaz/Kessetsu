/// <reference lib="webworker" />
import type {
  BrowserAnalysisPlan,
  BrowserSimulationPlan,
  ComplexValue,
  Dataset,
  EngineResult,
  SimulationResult,
  WorkerRequest,
  WorkerResponse,
} from './types';

export interface EngineInstance {
  start(): Promise<void>;
  setNetList(input: string): void;
  runSim(): Promise<EngineResult>;
  getInitInfo(): string;
  getInfo?(): string;
  getError(): string[];
  __getSpiceModuleForTests?(): {
    FS?: {
      analyzePath?(path: string): { exists: boolean };
      unlink?(path: string): void;
    };
  } | null;
}

const BENIGN_NGSPICE_LINE = /^(?:Note:|Using SPARSE |Warning: can't find the initialization file spinit\.)/i;

export function isBenignNgspiceLine(line: string): boolean {
  return BENIGN_NGSPICE_LINE.test(line.trim());
}

function canonicalSignalName(name: string): string {
  const lower = name.trim().toLowerCase();
  const voltage = /^v\((.+)\)$/.exec(lower);
  if (voltage) return voltage[1];
  const current = /^i\((.+)\)$/.exec(lower);
  if (current) return current[1].startsWith('@') ? current[1] : `${current[1]}#branch`;
  return lower;
}

function finiteNumbers(values: number[], label: string): number[] {
  if (values.some((value) => !Number.isFinite(value))) {
    throw new Error(`${label} contains a non-finite value`);
  }
  return values;
}

function realValues(values: number[] | ComplexValue[], label: string): number[] {
  if (values.some((value) => typeof value !== 'number')) {
    throw new Error(`${label} unexpectedly contains complex data`);
  }
  return finiteNumbers(values as number[], label);
}

function complexValues(values: number[] | ComplexValue[], label: string): ComplexValue[] {
  if (values.some((value) => typeof value === 'number')) {
    throw new Error(`${label} unexpectedly contains real data`);
  }
  const complex = values as ComplexValue[];
  for (const value of complex) {
    if (!Number.isFinite(value.real) || !Number.isFinite(value.img)) {
      throw new Error(`${label} contains a non-finite complex value`);
    }
  }
  return complex;
}

function assertShape(result: EngineResult) {
  if (result.data.length !== result.numVariables || result.variableNames.length !== result.numVariables) {
    throw new Error('Simulator result variable count does not match its metadata');
  }
  for (const series of result.data) {
    if (series.values.length !== result.numPoints) {
      throw new Error(`Simulator series '${series.name}' has an invalid point count`);
    }
  }
}

function convertDataset(plan: BrowserAnalysisPlan, result: EngineResult): Dataset {
  assertShape(result);
  if (plan.analysis.kind === 'operating_point') {
    const values: Record<string, number> = {};
    for (const signal of result.data) {
      const series = realValues(signal.values, signal.name);
      const value = series.at(-1);
      if (value === undefined) throw new Error(`Operating-point signal '${signal.name}' is empty`);
      values[canonicalSignalName(signal.name)] = value;
    }
    return { kind: 'operating_point', values };
  }

  const [axis, ...signals] = result.data;
  if (!axis) throw new Error('Simulator result has no scale vector');

  if (plan.analysis.kind === 'ac') {
    const frequencies = complexValues(axis.values, axis.name).map((value) => value.real);
    const mapped: Record<string, { real: number[]; imaginary: number[] }> = {};
    for (const signal of signals) {
      const values = complexValues(signal.values, signal.name);
      mapped[canonicalSignalName(signal.name)] = {
        real: values.map((value) => value.real),
        imaginary: values.map((value) => value.img),
      };
    }
    return { kind: 'ac', frequency_hz: finiteNumbers(frequencies, axis.name), signals: mapped };
  }

  const axisValues = realValues(axis.values, axis.name);
  const mapped: Record<string, number[]> = {};
  for (const signal of signals) {
    mapped[canonicalSignalName(signal.name)] = realValues(signal.values, signal.name);
  }
  const series = { axis: { name: canonicalSignalName(axis.name), values: axisValues }, signals: mapped };
  return plan.analysis.kind === 'transient' ? { kind: 'transient', ...series } : { kind: 'dc_sweep', ...series };
}

function simulatorVersion(info: string, results: EngineResult[]): string {
  const match = `${info}\n${results.map((result) => result.header).join('\n')}`.match(/ngspice-[^\s,:]+/i);
  return match?.[0] ?? 'ngspice-wasm-unknown';
}

function clearStaleRawOutput(simulation: EngineInstance) {
  try {
    const fs = simulation.__getSpiceModuleForTests?.()?.FS;
    if (fs?.analyzePath?.('out.raw')?.exists) {
      fs.unlink?.('out.raw');
    }
  } catch {
    // Virtual FS cleanup is defensive only; ignore if unavailable.
  }
}

export function createPlanExecutor(
  loadEngine: () => Promise<EngineInstance>,
  onProgress?: (progress: { id: number; completed: number; total: number; message: string }) => void,
) {
  let cachedSimulation: EngineInstance | null = null;
  let cachedInitInfo = '';

  return async function executePlan(
    id: number,
    plan: BrowserSimulationPlan,
    includeRawLog: boolean,
  ): Promise<SimulationResult> {
    if (plan.schema_version !== 'kessetsu.simulation.v1') {
      throw new Error(`Unsupported simulation plan schema: ${plan.schema_version}`);
    }

    let simulation = cachedSimulation;
    if (!simulation) {
      onProgress?.({
        id,
        completed: 0,
        total: plan.analyses.length,
        message: 'Loading local Ngspice WASM engine (~5.8 MB, cached locally)…',
      });
      simulation = await loadEngine();
      onProgress?.({
        id,
        completed: 0,
        total: plan.analyses.length,
        message: 'Starting local Ngspice engine…',
      });
      await simulation.start();
      cachedSimulation = simulation;
      cachedInitInfo = simulation.getInitInfo();
    }

    const engineResults: EngineResult[] = [];
    const datasets: SimulationResult['datasets'] = [];
    const warnings: string[] = [];
    const rawStderr: string[] = [];
    const rawStdout: string[] = cachedInitInfo ? [cachedInitInfo.trim()] : [];

    try {
      for (const analysisPlan of plan.analyses) {
        onProgress?.({
          id,
          completed: analysisPlan.index,
          total: plan.analyses.length,
          message: `Running ${analysisPlan.analysis.kind.replace('_', ' ')}…`,
        });
        clearStaleRawOutput(simulation);
        simulation.setNetList(analysisPlan.netlist);
        const result = (await simulation.runSim()) as EngineResult;
        engineResults.push(result);
        const runInfo = simulation.getInfo?.()?.trim();
        if (result.header.trim()) rawStdout.push(result.header.trim());
        if (runInfo) rawStdout.push(runInfo);
        for (const message of simulation.getError()) {
          if (!rawStderr.includes(message)) rawStderr.push(message);
          if (!isBenignNgspiceLine(message) && !warnings.includes(message)) {
            warnings.push(message);
          }
        }
        datasets.push({
          index: analysisPlan.index,
          analysis: analysisPlan.analysis,
          data: convertDataset(analysisPlan, result),
        });
      }
    } catch (error: unknown) {
      // Discard cached engine instance if a run fails so the next run starts clean.
      cachedSimulation = null;
      cachedInitInfo = '';
      const rawLog = {
        stdout: rawStdout.join('\n').trim(),
        stderr: rawStderr.join('\n').trim(),
      };
      const wrapped = error instanceof Error ? error : new Error(String(error));
      (wrapped as Error & { rawLog?: { stdout: string; stderr: string } }).rawLog = rawLog;
      throw wrapped;
    }

    return {
      schema_version: 'kessetsu.simulation.v1',
      status: 'succeeded',
      analyses: plan.analyses.map((entry) => entry.analysis),
      simulator: {
        executable: 'browser-worker:eecircuit-engine@1.7.0',
        version: simulatorVersion(cachedInitInfo, engineResults),
      },
      process: { exit_code: 0, success: true },
      measurements: {},
      datasets,
      diagnostics: warnings.map((message) => ({
        code: 'KES-S003',
        severity: 'warning',
        kind: 'warning',
        message,
      })),
      warnings,
      errors: [],
      raw_log: {
        stdout: includeRawLog ? rawStdout.join('\n').trim() : '',
        stderr: includeRawLog ? rawStderr.join('\n').trim() : '',
      },
      artifacts: [],
    };
  };
}

const isWorkerGlobal =
  typeof self !== 'undefined'
  && typeof (self as Partial<DedicatedWorkerGlobalScope>).postMessage === 'function'
  && typeof (self as Partial<DedicatedWorkerGlobalScope>).addEventListener === 'function';

if (isWorkerGlobal) {
  const context = self as DedicatedWorkerGlobalScope;

  // eecircuit-engine forwards every Ngspice stderr line to console.error, including
  // informational "Note: v_vin: has no value, DC 0 assumed" messages. Route benign
  // Ngspice notes to console.debug while keeping real errors on console.error.
  const originalConsoleError = console.error.bind(console);
  console.error = (...args: unknown[]) => {
    if (args.length > 0 && typeof args[0] === 'string' && isBenignNgspiceLine(args[0])) {
      console.debug(...args);
      return;
    }
    originalConsoleError(...args);
  };

  const send = (message: WorkerResponse) => {
    context.postMessage(message);
  };

  const executePlan = createPlanExecutor(
    async () => {
      // Keep the Worker bootstrap tiny and observable. Importing the engine at the
      // module top level delays registration of the message handler until its
      // large embedded model library has been parsed.
      const { Simulation } = await import('eecircuit-engine');
      return new Simulation() as unknown as EngineInstance;
    },
    (progress) => send({ type: 'progress', ...progress }),
  );

  context.addEventListener('message', (event: MessageEvent<WorkerRequest>) => {
    const request = event.data;
    if (request.type !== 'run') return;
    void executePlan(request.id, request.plan, request.includeRawLog)
      .then((result) => send({ type: 'result', id: request.id, result }))
      .catch((error: unknown) => {
        const rawLog = (error as { rawLog?: { stdout: string; stderr: string } } | null)?.rawLog;
        send({
          type: 'error',
          id: request.id,
          message: error instanceof Error ? error.message : String(error),
          rawLog,
        });
      });
  });
}
