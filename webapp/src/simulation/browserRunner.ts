import SimulationWorker from './simulation.worker?worker';
import type { BrowserSimulationPlan, SimulationResult, WorkerRequest, WorkerResponse } from './types';

export type RunnerProgress = { completed: number; total: number; message: string };

export class SimulationCancelledError extends Error {
  constructor() {
    super('Simulation cancelled');
    this.name = 'SimulationCancelledError';
  }
}

export class SimulationTimeoutError extends Error {
  constructor(timeoutMs: number) {
    super(`Simulation timed out after ${timeoutMs} ms`);
    this.name = 'SimulationTimeoutError';
  }
}

export class SimulationExecutionError extends Error {
  readonly rawLog?: { stdout: string; stderr: string };

  constructor(message: string, rawLog?: { stdout: string; stderr: string }) {
    super(message);
    this.name = 'SimulationExecutionError';
    this.rawLog = rawLog;
  }
}

export class BrowserSimulationRunner {
  private worker: Worker | null = null;
  private nextId = 1;
  private activeId: number | null = null;
  private rejectActive: ((reason: Error) => void) | null = null;
  private activeTimeout: ReturnType<typeof setTimeout> | null = null;
  private readonly workerFactory: () => Worker;

  constructor(workerFactory: () => Worker = () => new SimulationWorker()) {
    this.workerFactory = workerFactory;
  }

  private ensureWorker() {
    if (!this.worker) {
      this.worker = this.workerFactory();
    }
    return this.worker;
  }

  run(
    plan: BrowserSimulationPlan,
    options: {
      timeoutMs?: number;
      includeRawLog?: boolean;
      onProgress?: (progress: RunnerProgress) => void;
    } = {},
  ): Promise<SimulationResult> {
    if (this.activeId !== null) {
      this.cancel();
    }
    const id = this.nextId++;
    this.activeId = id;
    const worker = this.ensureWorker();
    const timeoutMs = Math.max(1, options.timeoutMs ?? 30_000);

    return new Promise((resolve, reject) => {
      const finish = (terminateWorker: boolean) => {
        globalThis.clearTimeout(timeout);
        if (terminateWorker) {
          worker.terminate();
          if (this.worker === worker) this.worker = null;
        } else {
          worker.onmessage = null;
          worker.onerror = null;
        }
        if (this.activeId === id) this.activeId = null;
        if (this.activeTimeout === timeout) this.activeTimeout = null;
        if (this.rejectActive === reject) this.rejectActive = null;
      };

      const timeout = globalThis.setTimeout(() => {
        if (this.activeId !== id) return;
        finish(true);
        reject(new SimulationTimeoutError(timeoutMs));
      }, timeoutMs);
      this.activeTimeout = timeout;
      this.rejectActive = reject;

      worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
        const message = event.data;
        if (message.id !== id || this.activeId !== id) return;
        if (message.type === 'progress') {
          options.onProgress?.(message);
          return;
        }
        if (message.type === 'result') {
          finish(false);
          resolve(message.result);
        } else {
          finish(true);
          reject(new SimulationExecutionError(message.message, message.rawLog));
        }
      };
      worker.onerror = (event) => {
        if (this.activeId !== id) return;
        finish(true);
        reject(new Error(event.message || 'Simulation worker crashed'));
      };
      const request: WorkerRequest = {
        type: 'run',
        id,
        plan,
        includeRawLog: options.includeRawLog ?? false,
      };
      worker.postMessage(request);
    });
  }

  cancel() {
    if (this.activeId === null) return;
    const reject = this.rejectActive;
    this.activeId = null;
    if (this.activeTimeout !== null) globalThis.clearTimeout(this.activeTimeout);
    this.activeTimeout = null;
    this.rejectActive = null;
    this.worker?.terminate();
    this.worker = null;
    reject?.(new SimulationCancelledError());
  }

  dispose() {
    this.cancel();
    this.worker?.terminate();
    this.worker = null;
  }
}
