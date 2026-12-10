import { Activity, Check, CircuitBoard, Code2, Columns2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { BrandWordmark } from './BrandWordmark';
import previewSource from '../../../examples/rc_low_pass.kess?raw';
import previewSvg from '../assets/rc-preview.svg?raw';

type PlayState = 'static' | 'armed' | 'playing';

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

export function WebHubPreview() {
  const [ref, state] = usePlayOnView();
  const playClass = state === 'static' ? '' : ` is-armed${state === 'playing' ? ' is-playing' : ''}`;
  return (
    <figure ref={ref} className={`hub-preview${playClass}`} aria-label="Kessetsu Web Hub product preview">
      <div className="preview-header">
        <div className="preview-header-left">
          <BrandWordmark />
          <span className="preview-doc-pill">rc_low_pass.kess</span>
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
          <pre>{previewSource.replace(/^\/\/.*\n/, '').trim()}</pre>
        </section>
        <div className="preview-output">
          <section className="preview-schematic" aria-label="RC schematic preview">
            <strong>
              <span><CircuitBoard size={13} /> Auto-Schematic</span>
              <span className="preview-panel-badge">Connectivity verified</span>
            </strong>
            {/* Trusted checked-in Core export, never user-supplied markup. */}
            <div className="preview-generated-schematic" dangerouslySetInnerHTML={{ __html: previewSvg }} />
          </section>
          <section className="preview-results" aria-label="Simulation result preview">
            <strong>
              <span><Activity size={13} /> Ngspice Simulation &amp; Assertions</span>
              <span className="preview-panel-badge is-pass">5 / 5 PASS</span>
            </strong>
            <div className="preview-metrics-bar">
              <span><Check size={12} /> 5 / 5 requirements passed</span>
              <div className="preview-metric-pills">
                <code>cutoff = 1.000 kHz</code>
                <code>dc_gain = -0.004 dB</code>
                <code>phase@1kHz = -45.0°</code>
              </div>
            </div>
          </section>
        </div>
      </div>
      <figcaption>One deterministic Rust Core powers the browser Web Hub, the local CLI, and the built-in MCP server.</figcaption>
    </figure>
  );
}

