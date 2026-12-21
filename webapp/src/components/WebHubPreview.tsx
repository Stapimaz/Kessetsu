import { Activity, ArrowRight, Check, CircuitBoard, Code2, Columns2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { BrandWordmark } from './BrandWordmark';
import { firstExample, type HubPreviewExample, loadMoreExamples } from './hubPreviewExamples';

/** How long an example stays on screen before advancing. */
const HOLD_MS = 7500;
const FADE_MS = 320;

/**
 * Landing-page preview of the Web Hub. Always renders immediately visible (no opacity: 0
 * scroll-gating) and loads additional examples on mount so carousel switching works
 * reliably across scroll positions and reduced-motion preferences.
 */
export function WebHubPreview() {
  const [examples, setExamples] = useState<readonly HubPreviewExample[]>([firstExample]);
  const [index, setIndex] = useState(0);
  const [leaving, setLeaving] = useState(false);
  const [reducedMotion, setReducedMotion] = useState(false);
  const paused = useRef(false);

  useEffect(() => {
    setReducedMotion(Boolean(window.matchMedia?.('(prefers-reduced-motion: reduce)').matches));
    let cancelled = false;
    loadMoreExamples()
      .then((more) => { if (!cancelled) setExamples([firstExample, ...more]); })
      .catch(() => { /* Keep showing the first example. */ });
    return () => { cancelled = true; };
  }, []);

  useEffect(() => {
    if (reducedMotion || examples.length < 2) return;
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
  }, [reducedMotion, examples.length, index]);

  const example = examples[index];
  return (
    <figure
      className={`hub-preview${leaving ? ' is-leaving' : ''}`}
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
              <span className="code-line" key={row}>{line || '\u00a0'}</span>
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
        <span>One deterministic Rust Core powers the browser Web Hub, local CLI, and MCP server.</span>
        <div className="preview-caption-actions">
          {examples.length > 1 ? (
            <span className="preview-dots" role="group" aria-label="Choose preview example">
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
          <a className="preview-open-link" href="#editor">
            Open in Web Hub <ArrowRight size={12} />
          </a>
        </div>
      </figcaption>
    </figure>
  );
}
