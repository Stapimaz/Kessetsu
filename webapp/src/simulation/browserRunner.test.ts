import { describe, expect, it, vi } from 'vitest';
import {
  BrowserSimulationRunner,
  SimulationCancelledError,
  SimulationExecutionError,
  SimulationTimeoutError,
} from './browserRunner';
import {
  createPlanExecutor,
  isBenignNgspiceLine,
  type EngineInstance,
} from './simulation.worker';
import type { BrowserSimulationPlan, EngineResult, SimulationResult, WorkerRequest, WorkerResponse } from './types';

const plan: BrowserSimulationPlan = {
  schema_version: 'kessetsu.simulation.v1',
  simulator_adapter: 'eecircuit-engine@1.7.0',
  analyses: [],
};

const result: SimulationResult = {
  schema_version: 'kessetsu.simulation.v1',
  status: 'succeeded',
  analyses: [],
  simulator: { executable: 'test', version: 'test' },
  process: { exit_code: 0, success: true },
  measurements: {},
  datasets: [],
  diagnostics: [],
  warnings: [],
  errors: [],
  raw_log: { stdout: '', stderr: '' },
  artifacts: [],
};

class FakeWorker {
  onmessage: ((event: MessageEvent<WorkerResponse>) => void) | null = null;
  onerror: ((event: ErrorEvent) => void) | null = null;
  terminated = false;
  request: WorkerRequest | null = null;
  requests: WorkerRequest[] = [];

  postMessage(request: WorkerRequest) {
    this.request = request;
    this.requests.push(request);
  }

  terminate() {
    this.terminated = true;
  }

  respond(message: WorkerResponse) {
    this.onmessage?.({ data: message } as MessageEvent<WorkerResponse>);
  }

  crash(message: string) {
    this.onerror?.({ message } as ErrorEvent);
  }
}

function runnerWith(...workers: FakeWorker[]) {
  return new BrowserSimulationRunner(() => {
    const worker = workers.shift();
    if (!worker) throw new Error('test worker pool exhausted');
    return worker as unknown as Worker;
  });
}

describe('BrowserSimulationRunner lifecycle', () => {
  it('reuses a warm worker across sequential successful runs and preserves it across idle cancel()', async () => {
    const warmWorker = new FakeWorker();
    const factory = vi.fn(() => warmWorker as unknown as Worker);
    const runner = new BrowserSimulationRunner(factory);

    const first = runner.run(plan);
    const firstId = warmWorker.request?.id ?? -1;
    warmWorker.respond({ type: 'result', id: firstId, result });
    await expect(first).resolves.toEqual(result);
    expect(warmWorker.terminated).toBe(false);

    // Idle cancel (e.g. while typing in editor) must keep the warm worker alive.
    runner.cancel();
    expect(warmWorker.terminated).toBe(false);

    const second = runner.run(plan);
    const secondId = warmWorker.request?.id ?? -1;
    expect(secondId).toBeGreaterThan(firstId);
    warmWorker.respond({ type: 'result', id: secondId, result });
    await expect(second).resolves.toEqual(result);
    expect(factory).toHaveBeenCalledTimes(1);
    expect(warmWorker.requests).toHaveLength(2);
    expect(warmWorker.terminated).toBe(false);

    // dispose() cleans up the warm worker when unmounting.
    runner.dispose();
    expect(warmWorker.terminated).toBe(true);
  });

  it('hard-cancels an active worker and rejects the active promise', async () => {
    const worker = new FakeWorker();
    const runner = runnerWith(worker);
    const pending = runner.run(plan);
    runner.cancel();
    await expect(pending).rejects.toBeInstanceOf(SimulationCancelledError);
    expect(worker.terminated).toBe(true);
  });

  it('times out, terminates and returns a typed timeout error', async () => {
    vi.useFakeTimers();
    const worker = new FakeWorker();
    const pending = runnerWith(worker).run(plan, { timeoutMs: 25 });
    const rejection = expect(pending).rejects.toBeInstanceOf(SimulationTimeoutError);
    await vi.advanceTimersByTimeAsync(25);
    await rejection;
    expect(worker.terminated).toBe(true);
    vi.useRealTimers();
  });

  it('terminates on worker execution error, preserves rawLog, and recovers with a fresh worker', async () => {
    const failed = new FakeWorker();
    const recovered = new FakeWorker();
    const runner = runnerWith(failed, recovered);

    const first = runner.run(plan, { includeRawLog: true });
    const firstId = failed.request?.id ?? -1;
    failed.respond({
      type: 'error',
      id: firstId,
      message: 'Singular matrix',
      rawLog: { stdout: 'ngspice-45.2', stderr: 'Error: singular matrix' },
    });
    await expect(first).rejects.toMatchObject({
      name: 'SimulationExecutionError',
      message: 'Singular matrix',
      rawLog: { stdout: 'ngspice-45.2', stderr: 'Error: singular matrix' },
    });
    await expect(first).rejects.toBeInstanceOf(SimulationExecutionError);
    expect(failed.terminated).toBe(true);

    const second = runner.run(plan);
    const secondId = recovered.request?.id ?? -1;
    recovered.respond({ type: 'result', id: secondId, result });
    await expect(second).resolves.toEqual(result);
    expect(recovered.terminated).toBe(false);
  });

  it('recovers with a fresh worker after a crash', async () => {
    const crashed = new FakeWorker();
    const recovered = new FakeWorker();
    const runner = runnerWith(crashed, recovered);
    const first = runner.run(plan);
    crashed.crash('synthetic crash');
    await expect(first).rejects.toThrow('synthetic crash');
    expect(crashed.terminated).toBe(true);

    const second = runner.run(plan);
    const id = recovered.request?.id ?? -1;
    recovered.respond({ type: 'result', id, result });
    await expect(second).resolves.toEqual(result);
  });

  it('suppresses a terminated worker stale result', async () => {
    const stale = new FakeWorker();
    const current = new FakeWorker();
    const runner = runnerWith(stale, current);
    const first = runner.run(plan);
    const firstId = stale.request?.id ?? -1;
    const firstRejection = expect(first).rejects.toBeInstanceOf(SimulationCancelledError);
    const second = runner.run(plan);
    await firstRejection;

    stale.respond({ type: 'result', id: firstId, result });
    const secondId = current.request?.id ?? -1;
    current.respond({ type: 'result', id: secondId, result });
    await expect(second).resolves.toEqual(result);
  });
});

describe('warm simulation worker state isolation and Ngspice logging', () => {
  it('classifies benign Ngspice Note lines separately from real warnings', () => {
    expect(isBenignNgspiceLine('Note: v_vin: has no value, DC 0 assumed')).toBe(true);
    expect(isBenignNgspiceLine('Note: No compatibility mode selected!')).toBe(true);
    expect(isBenignNgspiceLine('Using SPARSE 1.3 as Direct Linear Solver')).toBe(true);
    expect(isBenignNgspiceLine('Warning: singular matrix: check node out')).toBe(false);
    expect(isBenignNgspiceLine('doAnalyses: TRAN: Timestep too small')).toBe(false);
  });

  it('reuses one initialized engine across two different circuits without leaking signals or warnings', async () => {
    let activeNetlist = '';
    let hasRawFile = false;
    const unlinkedPaths: string[] = [];
    const startSpy = vi.fn(async () => undefined);

    const fakeEngine: EngineInstance = {
      start: startSpy,
      setNetList: (input: string) => { activeNetlist = input; },
      runSim: async (): Promise<EngineResult> => {
        hasRawFile = true;
        if (activeNetlist.includes('CIRCUIT_A')) {
          return {
            header: 'Circuit A ngspice-45.2',
            numVariables: 2,
            variableNames: ['v(in)', 'v(out_a)'],
            numPoints: 1,
            dataType: 'real',
            data: [
              { name: 'v(in)', type: 'voltage', values: [5] },
              { name: 'v(out_a)', type: 'voltage', values: [2.5] },
            ],
          };
        }
        return {
          header: 'Circuit B ngspice-45.2',
          numVariables: 2,
          variableNames: ['v(vcc)', 'v(out_b)'],
          numPoints: 1,
          dataType: 'real',
          data: [
            { name: 'v(vcc)', type: 'voltage', values: [12] },
            { name: 'v(out_b)', type: 'voltage', values: [5.1] },
          ],
        };
      },
      getInitInfo: () => 'ngspice-45.2+ wasm ready',
      getInfo: () => activeNetlist.includes('CIRCUIT_A') ? 'Circuit A info' : 'Circuit B info',
      getError: () => activeNetlist.includes('CIRCUIT_A')
        ? ['Note: v_vin: has no value, DC 0 assumed', 'Warning: circuit A warning']
        : ['Note: v_vcc: has no value, DC 0 assumed'],
      __getSpiceModuleForTests: () => ({
        FS: {
          analyzePath: (path: string) => ({ exists: path === 'out.raw' && hasRawFile }),
          unlink: (path: string) => {
            unlinkedPaths.push(path);
            if (path === 'out.raw') hasRawFile = false;
          },
        },
      }),
    };

    const loadEngine = vi.fn(async () => fakeEngine);
    const progressMessages: string[] = [];
    const executePlan = createPlanExecutor(loadEngine, (p) => progressMessages.push(p.message));

    const planA: BrowserSimulationPlan = {
      schema_version: 'kessetsu.simulation.v1',
      simulator_adapter: 'eecircuit-engine@1.7.0',
      analyses: [{ index: 0, analysis: { kind: 'operating_point' }, netlist: '* CIRCUIT_A\n.op\n.end' }],
    };
    const planB: BrowserSimulationPlan = {
      schema_version: 'kessetsu.simulation.v1',
      simulator_adapter: 'eecircuit-engine@1.7.0',
      analyses: [{ index: 0, analysis: { kind: 'operating_point' }, netlist: '* CIRCUIT_B\n.op\n.end' }],
    };

    const resA = await executePlan(1, planA, true);
    const resB = await executePlan(2, planB, true);

    expect(loadEngine).toHaveBeenCalledTimes(1);
    expect(startSpy).toHaveBeenCalledTimes(1);
    expect(unlinkedPaths).toEqual(['out.raw']);
    expect(progressMessages[0]).toContain('Loading local Ngspice WASM engine');

    expect(resA.datasets[0].data).toEqual({ kind: 'operating_point', values: { in: 5, out_a: 2.5 } });
    expect(resA.warnings).toEqual(['Warning: circuit A warning']);
    expect(resA.raw_log.stderr).toContain('Note: v_vin: has no value, DC 0 assumed');

    // Circuit B must have zero leaked signals or warnings from Circuit A.
    expect(resB.datasets[0].data).toEqual({ kind: 'operating_point', values: { vcc: 12, out_b: 5.1 } });
    expect(resB.warnings).toEqual([]);
    expect(resB.raw_log.stderr).toBe('Note: v_vcc: has no value, DC 0 assumed');
  });
});
