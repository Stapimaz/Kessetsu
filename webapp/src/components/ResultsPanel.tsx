import { Activity, LoaderCircle, RotateCcw, Square, X, Zap } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState, type Dispatch, type SetStateAction } from 'react';
import type { CircuitIrSummary, SchematicSummary, SimulationState, SourceFeedback } from '../domain';
import type { Analysis, AssertionResult, BrowserEvaluation, Dataset } from '../simulation/types';
import {
  augmentDatasetWithDerivedSignals,
  nearestSampleIndex,
  preferredSignal,
  signalLabel,
  signalUnit,
  summarizeAcSeries,
  summarizeWaveformSeries,
  sweepAxis,
  zoomAroundPointer,
} from '../simulation/plot';
import { PanelHeader, type PanelWindowControls } from './PanelHeader';

const OVERLAY_COLORS = ['#60a5fa', '#f59e0b', '#c084fc', '#fb7185'];

interface OverlaySeries {
  label: string;
  color: string;
  values: number[];
}

interface Props {
  state: SimulationState;
  hasSimulationAttempt: boolean;
  message: string;
  simulationRawLog?: { stdout: string; stderr: string } | null;
  evaluation: BrowserEvaluation | null;
  compileSucceeded: boolean;
  sourceFeedback: SourceFeedback | null;
  simulationConfigured: boolean;
  circuitIr?: CircuitIrSummary | null;
  schematic?: SchematicSummary | null;
  extraPlotSignals?: string[];
  datasetIndex?: number;
  onDatasetIndexChange?: (index: number) => void;
  selectedSignal?: string | null;
  onSelectedSignalChange?: (signal: string | null) => void;
  overlaySignals?: string[];
  onOverlaySignalsChange?: Dispatch<SetStateAction<string[]>>;
  onResolveSource(): void;
  onRun(): void;
  onCancel(): void;
  panelControls: PanelWindowControls;
}

function engineering(value: number, unit = ''): string {
  if (!Number.isFinite(value)) return '—';
  if (unit.startsWith('dB') || unit === '°') return `${Number(value.toPrecision(4))} ${unit}`;
  if (value === 0) return `0 ${unit}`.trim();
  const absolute = Math.abs(value);
  const scales = [
    [1e9, 'G'], [1e6, 'M'], [1e3, 'k'], [1, ''], [1e-3, 'm'], [1e-6, 'µ'], [1e-9, 'n'], [1e-12, 'p'],
  ] as const;
  const [factor, prefix] = scales.find(([factor]) => absolute >= factor) ?? scales.at(-1)!;
  return `${(value / factor).toPrecision(4)} ${prefix}${unit}`.trim();
}

function measuredQuantity(value: number, unit: string) {
  const units: Record<string, string> = { volt: 'V', ampere: 'A', watt: 'W', hertz: 'Hz', second: 's', degree: '°', ohm: 'Ω', dimensionless: '', ratio: '' };
  const canonical = unit.toLowerCase();
  if (canonical === 'dimensionless' || canonical === 'ratio' || canonical === '') return Number(value.toPrecision(4)).toString();
  if (canonical === 'percent') return `${value.toPrecision(4)} %`;
  return engineering(value, units[canonical] ?? unit);
}

function partStressStatus(status: string) {
  if (status === 'within_provided_limit') return 'Within';
  if (status === 'exceeds_provided_limit') return 'Exceeds';
  return 'Unavailable';
}

function partRatingLabel(rating: string) {
  return rating.split('_').map((word) => word[0].toUpperCase() + word.slice(1)).join(' ');
}

interface PlotProps {
  title: string;
  primaryLabel: string;
  axis: number[];
  values: number[];
  overlays?: OverlaySeries[];
  pinnedIndices?: number[];
  onTogglePinIndex?(index: number): void;
  onClearPins?(): void;
  showMarkerBar?: boolean;
  axisName: string;
  axisUnit: string;
  valueUnit: string;
  logX?: boolean;
}

const PLOT_LEFT = 42;
const PLOT_RIGHT = 578;
const PLOT_WIDTH = PLOT_RIGHT - PLOT_LEFT;

function pointerPositionInPlot(svg: SVGSVGElement, clientX: number, clientY: number) {
  const matrix = svg.getScreenCTM();
  if (!matrix) return null;
  const point = svg.createSVGPoint();
  point.x = clientX;
  point.y = clientY;
  const local = point.matrixTransform(matrix.inverse());
  return Math.max(0, Math.min(1, (local.x - PLOT_LEFT) / PLOT_WIDTH));
}

function isSupplyNet(name: string): boolean {
  return /^(?:vcc|vee|vdd|vss|vpos|vneg|vp|vn)$/i.test(name);
}

function LinePlot({
  title,
  primaryLabel,
  axis,
  values,
  overlays = [],
  pinnedIndices = [],
  onTogglePinIndex,
  onClearPins,
  showMarkerBar = true,
  axisName,
  axisUnit,
  valueUnit,
  logX = false,
}: PlotProps) {
  const svgRef = useRef<SVGSVGElement>(null);
  const [zoom, setZoom] = useState<[number, number]>([0, 1]);
  const [cursor, setCursor] = useState<number | null>(null);
  useEffect(() => { setZoom([0, 1]); setCursor(null); }, [axis, values]);
  useEffect(() => {
    const svg = svgRef.current;
    if (!svg) return;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      const fraction = pointerPositionInPlot(svg, event.clientX, event.clientY) ?? 0.5;
      setZoom((current) => zoomAroundPointer(current, fraction, event.deltaY > 0));
    };
    svg.addEventListener('wheel', wheel, { passive: false });
    return () => svg.removeEventListener('wheel', wheel);
  }, []);
  const coordinates = useMemo(() => logX ? axis.map((value) => Math.log10(value)) : axis, [axis, logX]);
  const first = coordinates[0] ?? 0;
  const last = coordinates.at(-1) ?? 1;
  const domainMin = Math.min(first, last);
  const domainMax = Math.max(first, last);
  const minX = domainMin + zoom[0] * (domainMax - domainMin);
  const maxX = domainMin + zoom[1] * (domainMax - domainMin);
  const visible = useMemo(() => coordinates.flatMap((coordinate, index) =>
    coordinate >= minX && coordinate <= maxX ? [index] : []), [coordinates, minX, maxX]);
  const xValues = useMemo(() => visible.map((index) => coordinates[index]), [coordinates, visible]);
  const [minY, maxY] = useMemo(() => {
    let low = Infinity;
    let high = -Infinity;
    for (const index of visible) {
      low = Math.min(low, values[index]);
      high = Math.max(high, values[index]);
      for (const overlay of overlays) {
        const ov = overlay.values[index];
        if (ov !== undefined && Number.isFinite(ov)) {
          low = Math.min(low, ov);
          high = Math.max(high, ov);
        }
      }
    }
    return visible.length ? [low, high] : [0, 0];
  }, [overlays, values, visible]);
  const x = useCallback((value: number) => PLOT_LEFT + ((value - minX) / (maxX - minX || 1)) * PLOT_WIDTH, [minX, maxX]);
  const y = useCallback((value: number) => 174 - ((value - minY) / (maxY - minY || 1)) * 146, [minY, maxY]);
  const points = useMemo(() => xValues.map((value, index) => `${x(value)},${y(values[visible[index]])}`).join(' '), [xValues, values, visible, x, y]);
  const overlayPolylines = useMemo(() => overlays.map((overlay) => ({
    ...overlay,
    points: xValues.map((value, index) => `${x(value)},${y(overlay.values[visible[index]])}`).join(' '),
  })), [overlays, visible, x, xValues, y]);

  const localIndex = cursor === null ? null : nearestSampleIndex(xValues, minX + cursor * (maxX - minX));
  const cursorIndex = localIndex === null ? null : visible[localIndex];
  const cursorX = cursorIndex === null ? null : x(coordinates[cursorIndex]);
  const cursorPercent = cursorX === null ? 50 : Math.max(16, Math.min(84, (cursorX / 620) * 100));
  const physicalX = (value: number) => logX ? 10 ** value : value;
  const midY = (minY + maxY) / 2;

  const validPins = pinnedIndices.filter((idx) => idx >= 0 && idx < axis.length);

  return (
    <div className="plot-card">
      <div className="plot-card-header">
        <span className="plot-title">{title}</span>
        <div className="plot-legend" aria-label="Active traces">
          <span className="plot-legend-item">
            <i className="trace-dot" style={{ background: '#38dac2' }} />
            {primaryLabel}
          </span>
          {overlays.map((ov) => (
            <span key={ov.label} className="plot-legend-item" style={{ color: ov.color }}>
              <i className="trace-dot" style={{ background: ov.color }} />
              {ov.label}
            </span>
          ))}
        </div>
      </div>
      <div className="plot-wrap">
        <svg
          ref={svgRef}
          className="result-plot"
          viewBox="0 0 620 205"
          role="img"
          aria-label={`${axisName} plot`}
          onPointerMove={(event) => {
            setCursor(pointerPositionInPlot(
              event.currentTarget,
              event.clientX,
              event.clientY,
            ));
          }}
          onPointerLeave={() => setCursor(null)}
          onClick={(event) => {
            if (!onTogglePinIndex || !xValues.length) return;
            const fraction = pointerPositionInPlot(event.currentTarget, event.clientX, event.clientY);
            if (fraction === null) return;
            const nearestLocal = nearestSampleIndex(xValues, minX + fraction * (maxX - minX));
            if (nearestLocal !== null) {
              onTogglePinIndex(visible[nearestLocal]);
            }
          }}
        >
          <rect x={PLOT_LEFT} y="18" width={PLOT_WIDTH} height="156" className="plot-bg" />
          {[0, 0.25, 0.5, 0.75, 1].map((ratio) => <line key={ratio} x1={PLOT_LEFT} x2={PLOT_RIGHT} y1={28 + ratio * 146} y2={28 + ratio * 146} className="grid-line" />)}
          {overlayPolylines.map((overlay) => (
            <polyline
              key={overlay.label}
              points={overlay.points}
              className="signal-line overlay-signal-line"
              style={{ stroke: overlay.color }}
            />
          ))}
          <polyline points={points} className="signal-line" />
          {!visible.length && <text x="310" y="96" textAnchor="middle" className="axis-label">No recorded samples in this zoom range</text>}
          {validPins.map((pinIdx, markerNumber) => {
            const coord = coordinates[pinIdx];
            if (coord < minX || coord > maxX) return null;
            const px = x(coord);
            const py = y(values[pinIdx]);
            const label = `M${markerNumber + 1}`;
            return (
              <g key={`pin-${pinIdx}-${markerNumber}`} className={`pinned-marker pinned-marker-${markerNumber + 1}`}>
                <line x1={px} x2={px} y1="18" y2="174" className="pinned-marker-line" />
                <circle cx={px} cy={py} r="4.5" className="pinned-marker-dot" />
                <text x={Math.min(PLOT_RIGHT - 18, px + 5)} y="30" className="pinned-marker-tag">{label}</text>
              </g>
            );
          })}
          {cursorIndex !== null && (
            <>
              <line x1={cursorX!} x2={cursorX!} y1="18" y2="174" className="cursor-line" />
              <circle cx={cursorX!} cy={y(values[cursorIndex])} r="4.5" className="cursor-dot" />
              {overlays.map((ov) => (
                <circle
                  key={`cursor-ov-${ov.label}`}
                  cx={cursorX!}
                  cy={y(ov.values[cursorIndex])}
                  r="3.5"
                  fill={ov.color}
                  stroke="#0b1019"
                  strokeWidth="1.5"
                />
              ))}
            </>
          )}
          <text x={PLOT_LEFT} y="195" className="axis-label">{engineering(physicalX(minX), axisUnit)}</text>
          <text x={PLOT_RIGHT} y="195" textAnchor="end" className="axis-label">{engineering(physicalX(maxX), axisUnit)}</text>
          <text x="48" y="100" className="axis-sublabel">{engineering(midY, valueUnit)}</text>
          <text x="48" y="170" className="axis-sublabel">{engineering(minY, valueUnit)}</text>
          <text x="48" y="14" className="axis-label">{engineering(maxY, valueUnit)}</text>
        </svg>
        {cursorIndex !== null && (
          <output
            className="cursor-readout"
            style={{ left: `${cursorPercent}%` }}
            data-axis-value={axis[cursorIndex]}
            data-signal-value={values[cursorIndex]}
          >
            <strong className="cursor-axis">{engineering(axis[cursorIndex], axisUnit)}</strong>
            <span className="cursor-val-primary">{primaryLabel}: {engineering(values[cursorIndex], valueUnit)}</span>
            {overlays.map((ov) => (
              <span key={ov.label} className="cursor-val-overlay" style={{ color: ov.color }}>
                {ov.label}: {engineering(ov.values[cursorIndex], valueUnit)}
              </span>
            ))}
          </output>
        )}
        {zoom[1] - zoom[0] < 0.999 && <button className="plot-reset" onClick={() => setZoom([0, 1])}><RotateCcw size={12} /> Reset zoom</button>}
      </div>
      {showMarkerBar && validPins.length > 0 && (
        <div className="pinned-markers-bar" role="region" aria-label={`${axisName} pinned markers`}>
          {validPins.map((pinIdx, idx) => (
            <span key={`readout-${pinIdx}-${idx}`} className={`pinned-marker-chip marker-chip-${idx + 1}`}>
              <b>M{idx + 1}</b>
              <span>{engineering(axis[pinIdx], axisUnit)} · <strong>{engineering(values[pinIdx], valueUnit)}</strong></span>
              {overlays.map((ov) => (
                <small key={ov.label} style={{ color: ov.color }}>{ov.label}: {engineering(ov.values[pinIdx], valueUnit)}</small>
              ))}
            </span>
          ))}
          {validPins.length === 2 && (() => {
            const dx = axis[validPins[1]] - axis[validPins[0]];
            const dy = values[validPins[1]] - values[validPins[0]];
            const equivFreq = axisUnit === 's' && Math.abs(dx) > 1e-18 ? ` (${engineering(1 / Math.abs(dx), 'Hz')})` : '';
            return (
              <span className="pinned-marker-delta" data-testid="marker-delta">
                <b>Δ (M2−M1)</b>
                <span>Δ{axisName[0]}: {engineering(dx, axisUnit)}{equivFreq} · ΔY: {engineering(dy, valueUnit)}</span>
              </span>
            );
          })()}
          {onClearPins && (
            <button type="button" className="clear-markers-button" aria-label="Clear pinned markers" onClick={onClearPins}>
              <X size={11} /> Clear
            </button>
          )}
        </div>
      )}
    </div>
  );
}

function DatasetView({
  dataset,
  analysis,
  assertions,
  selectedSignal: controlledSignal,
  onSelectedSignalChange,
  overlaySignals: controlledOverlays,
  onOverlaySignalsChange,
}: {
  dataset: Dataset;
  analysis: Analysis;
  assertions: AssertionResult[];
  selectedSignal?: string | null;
  onSelectedSignalChange?: (signal: string | null) => void;
  overlaySignals?: string[];
  onOverlaySignalsChange?: Dispatch<SetStateAction<string[]>>;
}) {
  const signalNames = dataset.kind === 'operating_point' ? Object.keys(dataset.values) : Object.keys(dataset.signals);
  const preferred = preferredSignal(signalNames, assertions);
  const [internalSignal, setInternalSignal] = useState(preferred);
  const [internalOverlays, setInternalOverlays] = useState<string[]>([]);
  const [pinnedIndices, setPinnedIndices] = useState<number[]>([]);

  const requestedSignal = controlledSignal !== undefined ? controlledSignal : internalSignal;
  const setSignal = onSelectedSignalChange ?? setInternalSignal;
  const rawOverlaySignals = controlledOverlays ?? internalOverlays;
  const setOverlaySignals = onOverlaySignalsChange ?? setInternalOverlays;

  const sampleCount = dataset.kind === 'operating_point'
    ? 0
    : dataset.kind === 'ac'
      ? dataset.frequency_hz.length
      : dataset.axis.values.length;

  useEffect(() => {
    setPinnedIndices((current) => {
      const next = current.filter((idx) => idx >= 0 && idx < sampleCount);
      return next.length === current.length ? current : next;
    });
  }, [sampleCount]);

  const resolveExistingSignal = useCallback((candidate: string | null | undefined): string | undefined => {
    if (!candidate) return undefined;
    if (signalNames.includes(candidate)) return candidate;
    const lower = candidate.trim().toLowerCase();
    return signalNames.find((name) => name.toLowerCase() === lower);
  }, [signalNames]);

  const selectedSignal = resolveExistingSignal(requestedSignal) ?? preferred;
  const primaryUnit = signalUnit(selectedSignal);
  const compatibleOverlays = useMemo(
    () => signalNames
      .filter((name) => name !== selectedSignal && !name.includes('.') && signalUnit(name) === primaryUnit)
      .sort((a, b) => Number(isSupplyNet(a)) - Number(isSupplyNet(b)) || a.localeCompare(b)),
    [primaryUnit, selectedSignal, signalNames],
  );
  const activeOverlays = useMemo(
    () => rawOverlaySignals
      .map((item) => compatibleOverlays.find((name) => name.toLowerCase() === item.toLowerCase()))
      .filter((name): name is string => Boolean(name))
      .filter((name, idx, arr) => arr.indexOf(name) === idx)
      .slice(0, OVERLAY_COLORS.length),
    [compatibleOverlays, rawOverlaySignals],
  );

  const toggleOverlay = (name: string) => {
    setOverlaySignals((current) => {
      const has = current.some((item) => item.toLowerCase() === name.toLowerCase());
      if (has) return current.filter((item) => item.toLowerCase() !== name.toLowerCase());
      return [...current, name].slice(0, OVERLAY_COLORS.length);
    });
  };

  const togglePinIndex = useCallback((index: number) => {
    setPinnedIndices((current) => {
      if (current.includes(index)) return current.filter((item) => item !== index);
      if (current.length < 2) return [...current, index];
      return [current[0], index];
    });
  }, []);

  const pinSingleIndex = useCallback((index: number | null) => {
    if (index === null) return;
    setPinnedIndices((current) => (current.length === 1 && current[0] === index ? [] : [index]));
  }, []);

  const ac = useMemo(() => {
    if (dataset.kind !== 'ac') return null;
    const series = dataset.signals[selectedSignal];
    if (!series) return null;
    const magnitude = series.real.map((real, index) => 20 * Math.log10(Math.max(Math.hypot(real, series.imaginary[index]), Number.MIN_VALUE)));
    const phase = series.real.map((real, index) => Math.atan2(series.imaginary[index], real) * 180 / Math.PI);
    const summary = summarizeAcSeries(dataset.frequency_hz, magnitude, phase);
    const magOverlays: OverlaySeries[] = activeOverlays.flatMap((name, idx) => {
      const ov = dataset.signals[name];
      if (!ov) return [];
      return [{
        label: signalLabel(name),
        color: OVERLAY_COLORS[idx % OVERLAY_COLORS.length],
        values: ov.real.map((r, i) => 20 * Math.log10(Math.max(Math.hypot(r, ov.imaginary[i]), Number.MIN_VALUE))),
      }];
    });
    const phaseOverlays: OverlaySeries[] = activeOverlays.flatMap((name, idx) => {
      const ov = dataset.signals[name];
      if (!ov) return [];
      return [{
        label: signalLabel(name),
        color: OVERLAY_COLORS[idx % OVERLAY_COLORS.length],
        values: ov.real.map((r, i) => Math.atan2(ov.imaginary[i], r) * 180 / Math.PI),
      }];
    });
    return { magnitude, phase, summary, magOverlays, phaseOverlays };
  }, [activeOverlays, dataset, selectedSignal]);

  if (dataset.kind === 'operating_point') {
    return <div className="op-grid">{Object.entries(dataset.values).map(([name, value]) => (
      <div key={name}><span>{signalLabel(name)}</span><strong>{engineering(value, signalUnit(name))}</strong></div>
    ))}</div>;
  }

  if (signalNames.length === 0) {
    return <div className="result-empty">No plottable signals in this analysis.</div>;
  }

  const primarySignalLabel = signalLabel(selectedSignal);

  const signalToolbar = (
    <div className="signal-toolbar">
      <label className="signal-picker">Signal
        <select
          aria-label="Signal"
          value={selectedSignal}
          onChange={(event) => {
            const next = event.target.value;
            setSignal(next);
            setOverlaySignals((current) => current.filter((item) => item.toLowerCase() !== next.toLowerCase()));
          }}
        >
          {signalNames.map((name) => <option key={name} value={name}>{signalLabel(name)}</option>)}
        </select>
      </label>
      {compatibleOverlays.length > 0 && (
        <div className="trace-overlay-bar" role="group" aria-label="Compare traces">
          <span className="trace-overlay-label">Compare:</span>
          {compatibleOverlays.map((name) => {
            const activeIdx = activeOverlays.indexOf(name);
            const isActive = activeIdx >= 0;
            const color = isActive ? OVERLAY_COLORS[activeIdx % OVERLAY_COLORS.length] : undefined;
            return (
              <button
                key={name}
                type="button"
                className={`trace-chip${isActive ? ' is-active' : ''}`}
                aria-pressed={isActive}
                style={isActive ? { borderColor: color, color } : undefined}
                onClick={() => toggleOverlay(name)}
              >
                {isActive && <i className="trace-dot" style={{ background: color }} />}
                <span>{signalLabel(name)}</span>
              </button>
            );
          })}
        </div>
      )}
      <span className="plot-cursor-hint">Click plot to pin M1/M2 markers</span>
    </div>
  );

  if (dataset.kind === 'ac') {
    if (!ac) return null;
    const reference = primaryUnit === 'A' ? '1 A' : '1 V';
    const magnitudeUnit = primaryUnit === 'A' ? 'dB re 1 A' : 'dBV';
    const validAcPins = pinnedIndices.filter((idx) => idx >= 0 && idx < dataset.frequency_hz.length);
    return (
      <>
        {signalToolbar}
        {ac.summary && (
          <div className="quick-measurements" aria-label="Quick signal measurements" data-testid="quick-measurements">
            <button
              type="button"
              className="measurement-card is-interactive"
              title="Click to pin marker M1 at peak magnitude"
              onClick={() => pinSingleIndex(ac.summary!.peakIndex)}
            >
              <span>Peak</span>
              <strong>{engineering(ac.summary.peakMagnitudeDb, magnitudeUnit)}</strong>
              <small>@ {engineering(ac.summary.peakFrequencyHz, 'Hz')}</small>
            </button>
            <button
              type="button"
              className={`measurement-card${ac.summary.cutoffIndex !== null ? ' is-interactive' : ''}`}
              disabled={ac.summary.cutoffIndex === null}
              title={ac.summary.cutoffIndex !== null ? 'Click to pin marker M1 at -3 dB cutoff' : 'Signal does not cross -3 dB within this sweep'}
              onClick={() => pinSingleIndex(ac.summary!.cutoffIndex)}
            >
              <span>-3 dB Cutoff</span>
              <strong>{ac.summary.cutoffFrequencyHz !== null ? engineering(ac.summary.cutoffFrequencyHz, 'Hz') : '—'}</strong>
              <small>{ac.summary.cutoffFrequencyHz !== null ? 'Rel. to peak' : 'No -3 dB crossing'}</small>
            </button>
            <div className="measurement-card">
              <span>{ac.summary.cutoffFrequencyHz !== null ? 'Phase @ -3 dB' : 'Phase @ Peak'}</span>
              <strong>{engineering(ac.summary.phaseAtCutoffOrPeakDeg, '°')}</strong>
              <small>{primarySignalLabel}</small>
            </div>
            <button
              type="button"
              className="measurement-card is-interactive"
              title="Click to pin marker M1 at minimum magnitude"
              onClick={() => pinSingleIndex(ac.summary!.minIndex)}
            >
              <span>Min in Sweep</span>
              <strong>{engineering(ac.summary.minMagnitudeDb, magnitudeUnit)}</strong>
              <small>@ {engineering(ac.summary.minFrequencyHz, 'Hz')}</small>
            </button>
          </div>
        )}
        <p className="plot-explanation">Magnitude is 20 log₁₀(|{primarySignalLabel}| / {reference}), not output/input gain. Phase is the angle of this signal.</p>
        <div className="bode-grid">
          <LinePlot
            title={`Magnitude (re ${reference})`}
            primaryLabel={primarySignalLabel}
            axis={dataset.frequency_hz}
            values={ac.magnitude}
            overlays={ac.magOverlays}
            pinnedIndices={pinnedIndices}
            onTogglePinIndex={togglePinIndex}
            showMarkerBar={false}
            axisName="Frequency"
            axisUnit="Hz"
            valueUnit={magnitudeUnit}
            logX
          />
          <LinePlot
            title="Phase"
            primaryLabel={primarySignalLabel}
            axis={dataset.frequency_hz}
            values={ac.phase}
            overlays={ac.phaseOverlays}
            pinnedIndices={pinnedIndices}
            onTogglePinIndex={togglePinIndex}
            showMarkerBar={false}
            axisName="Frequency"
            axisUnit="Hz"
            valueUnit="°"
            logX
          />
        </div>
        {validAcPins.length > 0 && (
          <div className="pinned-markers-bar bode-markers-bar" role="region" aria-label="Frequency pinned markers">
            {validAcPins.map((pinIdx, idx) => (
              <span key={`bode-pin-${pinIdx}-${idx}`} className={`pinned-marker-chip marker-chip-${idx + 1}`}>
                <b>M{idx + 1}</b>
                <span>
                  {engineering(dataset.frequency_hz[pinIdx], 'Hz')} · <strong>{engineering(ac.magnitude[pinIdx], magnitudeUnit)}</strong> · <strong>{engineering(ac.phase[pinIdx], '°')}</strong>
                </span>
                {ac.magOverlays.map((ov, ovIdx) => (
                  <small key={ov.label} style={{ color: ov.color }}>
                    {ov.label}: {engineering(ov.values[pinIdx], magnitudeUnit)} ({engineering(ac.phaseOverlays[ovIdx]?.values[pinIdx] ?? 0, '°')})
                  </small>
                ))}
              </span>
            ))}
            {validAcPins.length === 2 && (() => {
              const df = dataset.frequency_hz[validAcPins[1]] - dataset.frequency_hz[validAcPins[0]];
              const dMag = ac.magnitude[validAcPins[1]] - ac.magnitude[validAcPins[0]];
              const dPhase = ac.phase[validAcPins[1]] - ac.phase[validAcPins[0]];
              return (
                <span className="pinned-marker-delta" data-testid="marker-delta">
                  <b>Δ (M2−M1)</b>
                  <span>ΔF: {engineering(df, 'Hz')} · ΔMag: {engineering(dMag, magnitudeUnit)} · ΔPhase: {engineering(dPhase, '°')}</span>
                </span>
              );
            })()}
            <button type="button" className="clear-markers-button" aria-label="Clear pinned markers" onClick={() => setPinnedIndices([])}>
              <X size={11} /> Clear
            </button>
          </div>
        )}
      </>
    );
  }

  const values = dataset.signals[selectedSignal];
  if (!values) return null;
  const horizontal = sweepAxis(analysis);
  const waveformSummary = summarizeWaveformSeries(dataset.axis.values, values);
  const waveformOverlays: OverlaySeries[] = activeOverlays.flatMap((name, idx) => {
    const ov = dataset.signals[name];
    if (!ov) return [];
    return [{
      label: signalLabel(name),
      color: OVERLAY_COLORS[idx % OVERLAY_COLORS.length],
      values: ov,
    }];
  });

  return (
    <>
      {signalToolbar}
      {waveformSummary && (
        <div className="quick-measurements" aria-label="Quick signal measurements" data-testid="quick-measurements">
          <button
            type="button"
            className="measurement-card is-interactive"
            title="Click to pin marker M1 at maximum value"
            onClick={() => pinSingleIndex(waveformSummary.maxIndex)}
          >
            <span>Max</span>
            <strong>{engineering(waveformSummary.maxValue, primaryUnit)}</strong>
            <small>@ {engineering(waveformSummary.maxAxis, horizontal.unit)}</small>
          </button>
          <button
            type="button"
            className="measurement-card is-interactive"
            title="Click to pin marker M1 at minimum value"
            onClick={() => pinSingleIndex(waveformSummary.minIndex)}
          >
            <span>Min</span>
            <strong>{engineering(waveformSummary.minValue, primaryUnit)}</strong>
            <small>@ {engineering(waveformSummary.minAxis, horizontal.unit)}</small>
          </button>
          <div className="measurement-card">
            <span>Peak-to-Peak</span>
            <strong>{engineering(waveformSummary.peakToPeak, primaryUnit)}</strong>
            <small>Δpp ({primarySignalLabel})</small>
          </div>
          <div className="measurement-card">
            <span>RMS / Avg</span>
            <strong>{engineering(waveformSummary.rms, primaryUnit)}</strong>
            <small>Avg: {engineering(waveformSummary.average, primaryUnit)}</small>
          </div>
        </div>
      )}
      <LinePlot
        title={`${horizontal.label} (${horizontal.unit})`}
        primaryLabel={primarySignalLabel}
        axis={dataset.axis.values}
        values={values}
        overlays={waveformOverlays}
        pinnedIndices={pinnedIndices}
        onTogglePinIndex={togglePinIndex}
        onClearPins={() => setPinnedIndices([])}
        axisName={horizontal.label}
        axisUnit={horizontal.unit}
        valueUnit={primaryUnit}
      />
    </>
  );
}

function analysisTabLabel(kind: Dataset['kind']): string {
  switch (kind) {
    case 'operating_point':
      return 'OP';
    case 'ac':
      return 'AC';
    case 'dc_sweep':
      return 'DC';
    case 'transient':
      return 'Transient';
  }
}

export function ResultsPanel({
  state,
  hasSimulationAttempt,
  message,
  simulationRawLog = null,
  evaluation,
  compileSucceeded,
  sourceFeedback,
  simulationConfigured,
  circuitIr,
  schematic,
  extraPlotSignals = [],
  datasetIndex: controlledDatasetIndex,
  onDatasetIndexChange,
  selectedSignal,
  onSelectedSignalChange,
  overlaySignals,
  onOverlaySignalsChange,
  onResolveSource,
  onRun,
  onCancel,
  panelControls,
}: Props) {
  const [internalDatasetIndex, setInternalDatasetIndex] = useState(0);
  const datasets = evaluation?.simulation.datasets ?? [];
  const rawDatasetIndex = controlledDatasetIndex ?? internalDatasetIndex;
  const datasetIndex = rawDatasetIndex >= 0 && rawDatasetIndex < datasets.length ? rawDatasetIndex : 0;
  const setDatasetIndex = onDatasetIndexChange ?? setInternalDatasetIndex;
  const selected = datasets[datasetIndex] ?? datasets[0];
  const augmentedSelectedData = useMemo(
    () => (selected
      ? augmentDatasetWithDerivedSignals(selected.data, circuitIr ?? null, schematic ?? null, extraPlotSignals)
      : null),
    [circuitIr, extraPlotSignals, schematic, selected],
  );
  const summary = evaluation?.assertions.summary;
  const isCheckingSource = sourceFeedback?.title === 'Checking source';
  const resultsStale = datasets.length > 0 && state !== 'succeeded' && state !== 'running';
  const showFirstRunGuide = !sourceFeedback && simulationConfigured && state === 'idle'
    && (message.startsWith('Run the simulation') || message.startsWith('This starter circuit') || message.startsWith('Imported from SPICE'));
  const needsAnalysis = !sourceFeedback && !simulationConfigured;
  const rerun = hasSimulationAttempt && (state === 'failed' || state === 'cancelled' || message.startsWith('Simulation results are out of date') || message.startsWith('Model bindings changed'));
  const displayedMessage = sourceFeedback?.message ?? (needsAnalysis
    ? 'Your circuit is valid and can be exported. Add an analysis in Source to calculate its behavior.'
    : message);
  const statusText = useMemo(() => {
    if (sourceFeedback) return sourceFeedback.title;
    if (!simulationConfigured) return 'No analysis configured';
    if (state === 'running') return message;
    if (resultsStale) return 'Out of date — Run again';
    if (summary && summary.total > 0) return `${summary.passed}/${summary.total} requirements passed · ${evaluation?.simulation.simulator.version}`;
    if (state === 'succeeded') return `Simulation complete · ${evaluation?.simulation.simulator.version}`;
    if (state === 'failed') return 'Failed';
    if (state === 'cancelled') return 'Cancelled';
    if (message.startsWith('Simulation results are out of date')) return 'Out of date — Run again';
    if (message.startsWith('Model bindings changed')) return 'Results out of date';
    if (message.startsWith('Add a simulation command')) return 'Not configured';
    return 'Ready';
  }, [evaluation?.simulation.simulator.version, message, resultsStale, state, summary, sourceFeedback, simulationConfigured]);

  const effectiveLog = simulationRawLog ?? evaluation?.simulation.raw_log ?? null;
  const warnings = evaluation?.simulation.warnings ?? [];
  const logSections = [
    warnings.length > 0 ? `Warnings:\n${warnings.join('\n')}` : '',
    effectiveLog?.stderr?.trim() ? `Simulator stderr:\n${effectiveLog.stderr.trim()}` : '',
    effectiveLog?.stdout?.trim() ? `Simulator output:\n${effectiveLog.stdout.trim()}` : '',
  ].filter(Boolean);
  const showSimulatorLog = (state === 'failed' && (logSections.length > 0 || Boolean(message)))
    || warnings.length > 0;

  return (
    <section className="workspace-panel results-panel" aria-label="Circuit simulation" data-testid="simulation-summary" data-state={state}>
      <PanelHeader controls={panelControls} icon={<Activity size={15} />} title="Simulation">
        <div className="simulation-toolbar">
          <span className={`run-status status-${state}`} role="status">{statusText}</span>
          {state === 'running'
            ? <button className="simulation-run-button cancel-button" aria-label="Cancel simulation" onClick={onCancel}><Square size={12} /><span>Cancel</span></button>
            : <button className="simulation-run-button run-button" aria-label="Run simulation" title={sourceFeedback?.message ?? (needsAnalysis ? 'Add a simulation analysis in Source first.' : 'Simulate the current source and evaluate its assertions.')} onClick={onRun} disabled={!compileSucceeded || !simulationConfigured}><Zap size={13} /><span>{rerun ? 'Run again' : 'Run'}</span></button>}
        </div>
      </PanelHeader>
      <div className="results-body">
        {datasets.length > 0 ? (
          <>
            {(resultsStale || state === 'running') && (
              <div className="results-stale-banner" role="status">
                <span>
                  {state === 'running' && <LoaderCircle size={13} className="simulation-running-spinner" />}
                  {state === 'running'
                    ? message
                    : isCheckingSource
                      ? 'Checking source changes…'
                      : 'Simulation results are out of date — Run again to update.'}
                </span>
                {resultsStale && compileSucceeded && simulationConfigured && (
                  <button type="button" className="simulation-run-button run-button" onClick={onRun}>
                    <Zap size={12} /><span>Run again</span>
                  </button>
                )}
              </div>
            )}
            <div className={resultsStale || state === 'running' ? 'results-stale-content' : undefined}>
              <div className="analysis-tabs" role="tablist" aria-label="Analysis results">
                {datasets.map((dataset, index) => (
                  <button
                    key={dataset.index}
                    role="tab"
                    aria-selected={datasetIndex === index}
                    onClick={() => setDatasetIndex(index)}
                    data-testid="dataset-kind"
                  >{analysisTabLabel(dataset.data.kind)}</button>
                ))}
              </div>
              {selected && augmentedSelectedData && (
                <DatasetView
                  key={selected.index}
                  dataset={augmentedSelectedData}
                  analysis={selected.analysis}
                  assertions={evaluation?.assertions.assertions ?? []}
                  selectedSignal={selectedSignal}
                  onSelectedSignalChange={onSelectedSignalChange}
                  overlaySignals={overlaySignals}
                  onOverlaySignalsChange={onOverlaySignalsChange}
                />
              )}
            </div>
          </>
        ) : <div className={`result-empty result-${state}`}>
          {state === 'running'
            ? <LoaderCircle size={28} className="simulation-running-spinner" aria-hidden="true" />
            : <Activity size={28} aria-hidden="true" />}
          {sourceFeedback && <strong>{sourceFeedback.title}</strong>}
          {needsAnalysis && <strong>Add an analysis to simulate</strong>}
          {showFirstRunGuide && <strong>Ready to simulate</strong>}
          {state === 'running' && <strong>Running local Ngspice</strong>}
          <p>{displayedMessage}</p>
          {sourceFeedback?.actionLabel && <button className="secondary-button" onClick={onResolveSource}>{sourceFeedback.actionLabel}</button>}
          {needsAnalysis && <div className="simulation-help">
            <p>Start with <code>simulate op</code> on a new line for DC voltages and currents.</p>
            <a href={`${import.meta.env.BASE_URL}docs/reference/simulation-and-assertions/`} target="_blank" rel="noreferrer">Choose an analysis: operating point, AC, transient or DC sweep</a>
          </div>}
          {!sourceFeedback && !needsAnalysis && state === 'failed' && <div className="simulation-help">
            <p>No results were accepted. Check the error above and your source, then Run again.</p>
            <a href={`${import.meta.env.BASE_URL}docs/guides/troubleshooting/`} target="_blank" rel="noreferrer">Simulation troubleshooting</a>
          </div>}
          {!sourceFeedback && !needsAnalysis && state === 'cancelled' && <p>Your source is unchanged. Run again when you are ready.</p>}
          {showFirstRunGuide && <div className="result-empty-actions">
            <button type="button" className="simulation-run-button run-button result-empty-run" onClick={onRun}><Zap size={13} /><span>Simulate circuit</span></button>
          </div>}
        </div>}
        {showSimulatorLog && (
          <details className="simulator-log-drawer">
            <summary>
              Simulator log{warnings.length > 0 ? ` (${warnings.length} ${warnings.length === 1 ? 'warning' : 'warnings'})` : ''}
            </summary>
            <pre>{logSections.length > 0 ? logSections.join('\n\n') : message}</pre>
          </details>
        )}
        {state === 'succeeded' && summary?.total === 0 && <p className="simulation-help">Simulation completed without requirement checks. Add <code>assert</code> statements in Source to test measurable limits. <a href={`${import.meta.env.BASE_URL}docs/reference/simulation-and-assertions/`} target="_blank" rel="noreferrer">Learn about assertions</a></p>}
        {!!evaluation?.assertions.assertions.length && <div className={`requirements-wrap${resultsStale || state === 'running' ? ' results-stale-content' : ''}`}>
          <p className="plot-explanation">Requirement measurements and limits are listed below, not drawn as instantaneous waveform limits.</p>
          <table className="requirements-table" aria-label="Engineering requirements">
            <thead><tr><th>Status</th><th>Requirement</th><th>Measured</th><th>Limit</th></tr></thead>
            <tbody>{evaluation.assertions.assertions.map((assertion) => <tr key={assertion.code}>
              <td><span className={`assertion-${assertion.status.toLowerCase()}`}>{assertion.status}</span></td>
              <td><span hidden data-assertion-code={assertion.code} data-actual={assertion.actual ?? ''} />
                <span className="requirement-name">{assertion.metric}({assertion.signal})</span>
                {assertion.message && assertion.status !== 'PASS' && <small>{assertion.message}</small>}
              </td>
              <td>{assertion.actual == null ? '—' : measuredQuantity(assertion.actual, assertion.unit)}</td>
              <td>{assertion.comparator} {measuredQuantity(assertion.threshold, assertion.unit)}</td>
            </tr>)}</tbody>
          </table>
        </div>}
        {!!evaluation?.part_stress.results.length && <div className="requirements-wrap part-stress-wrap">
          <div className="part-stress-heading">
            <div><strong>Provided part limits</strong><span>Simulated model stress, kept separate from design requirements.</span></div>
            <small>{evaluation.part_stress.disclaimer}</small>
          </div>
          <table className="requirements-table part-stress-table" aria-label="Provided part limit comparison">
            <thead><tr><th>State</th><th>Part / measurement</th><th>Simulated</th><th>Provided limit</th><th>Recorded conditions</th></tr></thead>
            <tbody>{evaluation.part_stress.results.map((result) => <tr key={`${result.component}-${result.rating}`}>
              <td><span className={`part-stress-${result.status}`}>{partStressStatus(result.status)}</span></td>
              <td><span className="requirement-name">{result.component} · {partRatingLabel(result.rating)}</span>
                <small>{result.metric}({result.signal}){result.analysis ? ` · ${result.analysis}` : ''}</small>
              </td>
              <td>{result.actual == null ? '—' : measuredQuantity(result.actual, result.limit.unit)}
                {result.utilization_percent != null && <small>{result.utilization_percent.toPrecision(4)}% of limit</small>}
                {result.message && <small>{result.message}</small>}
              </td>
              <td>{measuredQuantity(result.limit.value, result.limit.unit)}</td>
              <td>{result.conditions}{result.source && <small>Source: {result.source}</small>}</td>
            </tr>)}</tbody>
          </table>
        </div>}
      </div>
    </section>
  );
}
