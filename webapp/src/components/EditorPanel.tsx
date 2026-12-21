import Editor, { type OnMount } from '@monaco-editor/react';
import { Code2, FileCode2 } from 'lucide-react';
import { useCallback, useEffect, useRef } from 'react';
import type { editor } from 'monaco-editor';
import type { CompileDiagnostic, CompileState } from '../domain';
import { examples, type ExampleId } from '../hooks/useKessetsuWorkspace';
import { monaco } from '../monaco';
import { PanelHeader, type PanelWindowControls } from './PanelHeader';

export interface SymbolRevealRequest {
  id: number;
  symbol: string;
}

const EXAMPLE_GROUPS: ReadonlyArray<{ label: string; ids: readonly ExampleId[] }> = [
  { label: 'Fundamentals', ids: ['rc', 'zener'] },
  { label: 'Amplifiers & Sensors', ids: ['gain', 'lm358_pwm_led', 'current_sense', 'power', 'discrete_amp'] },
  { label: 'Switched & Reusable', ids: ['sample_hold', 'filters', 'amplifiers'] },
  { label: 'Models & Studies', ids: ['comparator', 'memristor', 'study_filter', 'study_driver'] },
];

interface Props {
  code: string;
  diagnostics: CompileDiagnostic[];
  compileSucceeded: boolean;
  compileState: CompileState;
  revealRequest: number;
  symbolRevealRequest?: SymbolRevealRequest | null;
  selectedExample?: ExampleId;
  wasmLoaded?: boolean;
  onSelectExample?(id: ExampleId): void;
  onOpenSpiceConverter?(): void;
  onCodeChange(code: string): void;
  onConvertPastedSpice?(): void;
  panelControls: PanelWindowControls;
}

function findSymbolLine(code: string, symbol: string): number | null {
  const candidates = symbol.includes('_') ? [symbol, symbol.split('_')[0], symbol.split('_').slice(1).join('_')] : [symbol];
  const lines = code.split(/\r?\n/);
  for (const candidate of candidates) {
    if (!candidate) continue;
    const escaped = candidate.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const declPattern = new RegExp(
      `^\\s*(?:net|source|current_source|resistor|capacitor|inductor|diode|bjt|transistor|mosfet|jfet|opamp|vcvs|vccs|ccvs|cccs|switch|couple|device|subcircuit_instance|module)\\s+${escaped}\\b|\\buse\\s+\\S+\\s+(?:as\\s+)?${escaped}\\b`,
      'i',
    );
    for (let i = 0; i < lines.length; i += 1) {
      if (declPattern.test(lines[i])) return i + 1;
    }
  }
  for (const candidate of candidates) {
    if (!candidate) continue;
    const escaped = candidate.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const fallbackPattern = new RegExp(`\\b${escaped}\\b`, 'i');
    for (let i = 0; i < lines.length; i += 1) {
      if (fallbackPattern.test(lines[i])) return i + 1;
    }
  }
  return null;
}

export function EditorPanel({
  code,
  diagnostics,
  compileSucceeded,
  compileState,
  revealRequest,
  symbolRevealRequest = null,
  selectedExample,
  wasmLoaded = false,
  onSelectExample,
  onOpenSpiceConverter,
  onCodeChange,
  onConvertPastedSpice,
  panelControls,
}: Props) {
  const panelRef = useRef<HTMLElement | null>(null);
  const editorRef = useRef<editor.IStandaloneCodeEditor | null>(null);
  const modelRef = useRef<editor.ITextModel | null>(null);
  const previousRevealRequest = useRef(revealRequest);
  const previousSymbolRevealId = useRef<number | null>(symbolRevealRequest?.id ?? null);

  const applyMarkers = useCallback(() => {
    const model = modelRef.current;
    if (!model) return;
    const lineCount = model.getLineCount();
    monaco.editor.setModelMarkers(model, 'kessetsu-core', diagnostics.map((diagnostic) => {
      const line = Math.max(1, Math.min(diagnostic.line ?? 1, lineCount));
      const lineMaxColumn = model.getLineMaxColumn(line);
      const startColumn = Math.max(1, Math.min(diagnostic.column ?? 1, lineMaxColumn));
      const word = model.getWordAtPosition({ lineNumber: line, column: startColumn });
      const endColumn = word && word.endColumn > startColumn
        ? word.endColumn
        : Math.max(startColumn + 1, lineMaxColumn);
      return {
        severity: diagnostic.severity === 'error'
          ? monaco.MarkerSeverity.Error
          : diagnostic.severity === 'warning'
            ? monaco.MarkerSeverity.Warning
            : monaco.MarkerSeverity.Info,
        message: `[${diagnostic.code}/${diagnostic.stage}] ${diagnostic.message}`,
        startLineNumber: line,
        startColumn,
        endLineNumber: line,
        endColumn,
        code: diagnostic.code,
      };
    }));
  }, [diagnostics]);

  useEffect(applyMarkers, [applyMarkers]);

  useEffect(() => {
    if (!panelControls.visible || previousRevealRequest.current === revealRequest) return;
    previousRevealRequest.current = revealRequest;
    const diagnostic = diagnostics.find((item) => item.severity === 'error' && item.line);
    if (window.innerWidth <= 900) {
      panelRef.current?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    }
    // A recovery request must wait until the layout has actually restored Source.
    editorRef.current?.layout();
    if (diagnostic?.line) {
      editorRef.current?.revealLineInCenter(diagnostic.line);
      editorRef.current?.setPosition({ lineNumber: diagnostic.line, column: diagnostic.column ?? 1 });
    }
    editorRef.current?.focus();
  }, [diagnostics, revealRequest, panelControls.visible]);

  useEffect(() => {
    if (!panelControls.visible || !symbolRevealRequest || previousSymbolRevealId.current === symbolRevealRequest.id) return;
    previousSymbolRevealId.current = symbolRevealRequest.id;
    const lineNumber = findSymbolLine(code, symbolRevealRequest.symbol);
    const instance = editorRef.current;
    const model = modelRef.current;
    if (!instance || !lineNumber) return;
    if (window.innerWidth <= 900) {
      panelRef.current?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    }
    instance.layout();
    instance.revealLineInCenter(lineNumber);
    const maxCol = model ? model.getLineMaxColumn(lineNumber) : 1;
    instance.setSelection({
      startLineNumber: lineNumber,
      startColumn: 1,
      endLineNumber: lineNumber,
      endColumn: maxCol,
    });
    instance.focus();
  }, [code, panelControls.visible, symbolRevealRequest]);

  const onMount: OnMount = (instance) => {
    editorRef.current = instance;
    modelRef.current = instance.getModel();
    applyMarkers();
  };

  const reveal = (diagnostic: CompileDiagnostic) => {
    if (!diagnostic.line) return;
    editorRef.current?.revealLineInCenter(diagnostic.line);
    editorRef.current?.setPosition({ lineNumber: diagnostic.line, column: diagnostic.column ?? 1 });
    editorRef.current?.focus();
  };

  return (
    <section ref={panelRef} className="workspace-panel editor-panel" aria-label="Kessetsu source editor">
      <PanelHeader controls={panelControls} icon={<Code2 size={15} />} title="Source">
        <div className="source-header-tools">
          {onSelectExample && (
            <select
              className="source-example-select"
              aria-label="Choose example circuit"
              title="Load a starter example circuit"
              value={selectedExample ?? ''}
              onChange={(event) => {
                const value = event.target.value as ExampleId;
                if (value) onSelectExample(value);
              }}
            >
              <option value="" disabled>Examples…</option>
              {EXAMPLE_GROUPS.map((group) => (
                <optgroup key={group.label} label={group.label}>
                  {group.ids.map((id) => (
                    <option key={id} value={id}>{examples[id].label}</option>
                  ))}
                </optgroup>
              ))}
            </select>
          )}
          {onOpenSpiceConverter && (
            <button
              type="button"
              className="source-spice-button"
              disabled={!wasmLoaded}
              title="Paste or convert an existing SPICE netlist to .kess"
              onClick={onOpenSpiceConverter}
            >
              <FileCode2 size={12} />
              <span>Paste SPICE</span>
            </button>
          )}
        </div>
      </PanelHeader>
      <div className="editor-container">
        <Editor
          height="100%"
          language="kessetsu"
          theme="kessetsu-dark"
          value={code}
          onMount={onMount}
          onChange={(value) => onCodeChange(value ?? '')}
          options={{ minimap: { enabled: false }, fontSize: 14, lineHeight: 22, padding: { top: 12 }, automaticLayout: true }}
        />
      </div>
      <div className="inline-diagnostics" aria-label="Diagnostics" aria-live="polite">
        {onConvertPastedSpice && (
          <button
            type="button"
            className="diagnostic-row diagnostic-warning"
            onClick={onConvertPastedSpice}
          >
            <span>SPICE</span>
            <span>This looks like a SPICE netlist — click to convert it to .kess</span>
            <span className="diagnostic-location">Convert →</span>
          </button>
        )}
        {compileSucceeded && diagnostics.length === 0 ? (
          <span className="diagnostic-ok" data-testid="compile-success">Source valid · ERC and schematic connectivity passed</span>
        ) : diagnostics.length > 0 ? diagnostics.map((diagnostic, index) => (
          <button
            key={`${diagnostic.code}-${index}`}
            className={`diagnostic-row diagnostic-${diagnostic.severity}`}
            onClick={() => reveal(diagnostic)}
            disabled={!diagnostic.line}
          >
            <span>{diagnostic.code}</span>
            <span>{diagnostic.message}</span>
            {diagnostic.line && <span className="diagnostic-location">L{diagnostic.line}:{diagnostic.column ?? 1}</span>}
          </button>
        )) : <span className="diagnostic-pending">{compileState === 'loading' ? 'Loading circuit checks…' : compileState === 'checking' ? 'Checking your changes…' : 'Source needs attention. See the editor status above.'}</span>}
      </div>
    </section>
  );
}
