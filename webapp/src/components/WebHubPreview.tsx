import { Activity, Check, CircuitBoard, Code2, Columns2 } from 'lucide-react';
import { type CSSProperties, useEffect, useRef, useState } from 'react';
import { BrandWordmark } from './BrandWordmark';
import { firstExample, type HubPreviewExample, loadMoreExamples } from './hubPreviewExamples';

type PlayState = 'static' | 'armed' | 'playing';

/** How long an example stays on screen, including its ~2.5 s reveal. */
const HOLD_MS = 7000;
const FADE_MS = 450;

/**
 * Draws the preview schematic and reveals its results once the preview scrolls into view.
 * Server-rendered markup and reduced-motion visitors keep the final state; the preview is armed
 * (hidden) only when it is still below the fold at mount, so nothing visible flashes.
 */
function usePlayOnView() {
  const ref = useRef<HTMLElement>(null);
  const [state, setState] = useState<PlayState>('static');

  useEffect(() => {
    const element = ref.current;
    if (!element || typeof IntersectionObserver === 'undefined') return;
    if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return;
    if (element.getBoundingClientRect().top < window.innerHeight) return;
    setState('armed');
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) {
        setState('playing');
        observer.disconnect();
      }
    }, { threshold: 0.35 });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  return [ref, state] as const;
}

/**
 * Landing-page mock of the Web Hub. Once on screen it draws each example's schematic, reveals its
 * results, then fades to the next example; hovering pauses the rotation and the dots pick one.
 */
export function WebHubPreview() {
  const [ref, state] = usePlayOnView();
  const [examples, setExamples] = useState<readonly HubPreviewExample[]>([firstExample]);
  const [index, setIndex] = useState(0);
  const [leaving, setLeaving] = useState(false);
  const paused = useRef(false);

  useEffect(() => {
    if (state !== 'playing') return;
    let cancelled = false;
    loadMoreExamples()
      .then((more) => { if (!cancelled) setExamples([firstExample, ...more]); })
      .catch(() => { /* Keep showing the first example. */ });
    return () => { cancelled = true; };
  }, [state]);

  useEffect(() => {
    if (state !== 'playing' || examples.length < 2) return;
    let timer = 0;
    const advance = () => {
      if (paused.current) {
        timer = window.setTimeout(advance, 1000);
        return;
      }
      setLeaving(true);
      timer = window.setTimeout(() => {
        setLeaving(false);
        setIndex((current) => (current + 1) % examples.length);
      }, FADE_MS);
    };
    timer = window.setTimeout(advance, HOLD_MS);
    return () => window.clearTimeout(timer);
  }, [state, examples.length, index]);

  const example = examples[index];
  const playClass = state === 'static' ? '' : ` is-armed${state === 'playing' ? ' is-playing' : ''}`;
  return (
    <figure
      ref={ref}
      className={`hub-preview${playClass}${leaving ? ' is-leaving' : ''}`}
      aria-label="Kessetsu Web Hub product preview"
      onMouseEnter={() => { paused.current = true; }}
      onMouseLeave={() => { paused.current = false; }}
    >
      <div className="preview-header">
        <div className="preview-header-left">
          <BrandWordmark />
          <span key={example.file} className="preview-doc-pill">{example.file}</span>
        </div>
        <div className="preview-mode-tabs" aria-hidden="true">
          <span><CircuitBoard size={10} /> Schematic</span>
          <span><Activity size={10} /> Simulation</span>
          <span className="is-active"><Columns2 size={10} /> Split</span>
        </div>
        <small><Check size={10} /> Source valid · ERC clean</small>
      </div>
      <div className="preview-workspace">
        <section className="preview-source" aria-label="Circuit source preview">
          <strong><Code2 size={13} /> Source (.kess or SPICE)</strong>
          <pre key={example.file} tabIndex={0}>
            {example.source.split('\n').map((line, row) => (
              <span className="code-line" style={{ '--line': row } as CSSProperties} key={row}>{line || ' '}</span>
            ))}
          </pre>
        </section>
        <div className="preview-output">
          <section className="preview-schematic" aria-label="Generated schematic preview">
            <strong>
              <span><CircuitBoard size={13} /> Auto-Schematic</span>
              <span className="preview-panel-badge">Connectivity verified</span>
            </strong>
            {/* Trusted checked-in Core export, never user-supplied markup. */}
            <div key={example.file} className="preview-generated-schematic" dangerouslySetInnerHTML={{ __html: example.svg }} />
          </section>
          <section className="preview-results" aria-label="Simulation result preview">
            <strong>
              <span><Activity size={13} /> Ngspice Simulation &amp; Assertions</span>
              <span key={example.file} className="preview-panel-badge is-pass">{example.passed} PASS</span>
            </strong>
            <div key={example.file} className="preview-metrics-bar">
              <span><Check size={12} /> {example.passed} requirements passed</span>
              <div className="preview-metric-pills">
                {example.values.map((value) => <code key={value}>{value}</code>)}
              </div>
            </div>
          </section>
        </div>
      </div>
      <figcaption>
        <span>One deterministic Rust Core powers the browser Web Hub, the local CLI, and the built-in MCP server.</span>
        {examples.length > 1 ? (
          <span className="preview-dots">
            {examples.map((item, position) => (
              <button
                key={item.file}
                type="button"
                className={position === index ? 'is-active' : undefined}
                aria-label={`Show ${item.file}`}
                aria-pressed={position === index}
                onClick={() => { setLeaving(false); setIndex(position); }}
              />
            ))}
          </span>
        ) : null}
      </figcaption>
    </figure>
  );
}
