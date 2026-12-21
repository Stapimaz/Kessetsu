// Build-time only: reuse actual React surfaces and reviewed Markdown sources.
// The editor stays lazy/client-only; documentation ships no JavaScript runtime.
import { build } from 'esbuild';
import { Marked, Renderer } from 'marked';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, posix, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const web = resolve(import.meta.dirname, '..');
const repo = resolve(web, '..');
const dist = resolve(web, 'dist');
const base = process.env.KESSETSU_BASE_PATH ?? '/';
const origin = 'https://kessetsu.com/';
const escape = (text) => String(text).replace(/[&<>"']/g, (char) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[char]);
const rendererPath = resolve(web, 'node_modules/.cache/kessetsu-public-renderer.mjs');
const bundled = await build({
  absWorkingDir: web,
  stdin: { contents: `
    import { createElement } from 'react';
    import { renderToStaticMarkup } from 'react-dom/server';
    import { LandingPage } from './src/components/LandingPage';
    import { InstallPage } from './src/components/InstallPage';
    import { BrandWordmark } from './src/components/BrandWordmark';
    import { CircuitToolsIndex, CircuitToolsPage } from './src/components/CircuitToolsPage';
    export const landing = () => renderToStaticMarkup(createElement(LandingPage));
    export const install = () => renderToStaticMarkup(createElement(InstallPage));
    export const wordmark = () => renderToStaticMarkup(createElement(BrandWordmark));
    export const tools = () => renderToStaticMarkup(createElement(CircuitToolsIndex));
    export const tool = (toolId) => renderToStaticMarkup(createElement(CircuitToolsPage, { toolId }));
  `, resolveDir: web, sourcefile: 'public-renderer.ts' },
  bundle: true, platform: 'node', format: 'esm', packages: 'external', write: false,
  outfile: rendererPath, jsx: 'automatic', loader: { '.css': 'empty' },
  define: { 'import.meta.env.BASE_URL': JSON.stringify(base), 'process.env.NODE_ENV': '"production"' },
  plugins: [{ name: 'source-text', setup(builder) {
    builder.onResolve({ filter: /\?raw$/ }, ({ path, resolveDir }) => ({ path: resolve(resolveDir, path.slice(0, -4)), namespace: 'source-text' }));
    builder.onLoad({ filter: /.*/, namespace: 'source-text' }, ({ path }) => ({ contents: readFileSync(path, 'utf8'), loader: 'text' }));
  } }],
});
mkdirSync(dirname(rendererPath), { recursive: true });
writeFileSync(rendererPath, bundled.outputFiles[0].contents);
const surfaces = await import(pathToFileURL(rendererPath).href);
const template = readFileSync(resolve(dist, 'index.html'), 'utf8');

function page(title, description, route, body, { scripts = true, extraCss = '' } = {}) {
  let html = template;
  const replace = (pattern, replacement) => {
    if (!pattern.test(html)) throw new Error(`Missing public-page template field: ${pattern}`);
    html = html.replace(pattern, () => replacement);
  };
  replace(/<title>.*?<\/title>/, `<title>${escape(title)}</title>`);
  for (const [attribute, key, value] of [
    ['name', 'description', description], ['property', 'og:title', title],
    ['property', 'og:description', description], ['property', 'og:url', `${origin}${route}`],
    ['name', 'twitter:title', title], ['name', 'twitter:description', description],
  ]) replace(new RegExp(`<meta ${attribute}="${key}" content="[^"]*"\\s*/?>`), `<meta ${attribute}="${key}" content="${escape(value)}" />`);
  replace(/<link rel="canonical" href="[^"]*"\s*\/?>/, `<link rel="canonical" href="${origin}${route}" />`);
  replace(/<div id="root"><\/div>/, `<div id="root">${body}</div>`);
  if (!scripts) html = html.replace(/<script\b[^>]*>[\s\S]*?<\/script>/g, '').replace(/<link[^>]*rel="modulepreload"[^>]*>/g, '');
  return html.replace('</head>', `${extraCss}</head>`);
}

writeFileSync(resolve(dist, 'index.html'), page(
  'Kessetsu — Ngspice simulation, testbenches and auto-schematics',
  'Simulate analog circuits with real Ngspice, check PASS/FAIL testbenches, draw connectivity-verified schematics, and export to KiCad or LTspice — in browser WASM, CLI, and MCP.',
  '', `${surfaces.landing()}<noscript><p class="public-noscript">The interactive Web Hub requires JavaScript. You can still read the <a href="${base}docs/">documentation</a> or <a href="${base}install/">install the local CLI &amp; MCP server</a>.</p></noscript>`,
));
const installCss = readdirSync(resolve(dist, 'assets')).find((file) => /^InstallPage-.*\.css$/.test(file));
if (!installCss) throw new Error('Installation stylesheet is missing.');
mkdirSync(resolve(dist, 'install'), { recursive: true });
writeFileSync(resolve(dist, 'install/index.html'), page(
  'Install Kessetsu CLI & MCP — Kessetsu',
  'Install the kess CLI and built-in MCP server (kess mcp) on Windows, macOS, or Linux. SHA-256 verified downloads, no sudo, Ngspice setup, and AI client configuration.',
  'install/', `${surfaces.install()}<noscript><section class="public-noscript"><h2>Without JavaScript</h2><p>The steps above show Windows. On macOS or Linux, open Terminal and run <code>curl -fsSL https://kessetsu.com/install.sh | sh</code>. Open a new terminal and run <code>kess --version</code>. Before simulation, install Ngspice: <code>brew install ngspice</code> on macOS (requires Homebrew), or <code>sudo apt-get update &amp;&amp; sudo apt-get install ngspice</code> on Ubuntu/Debian; other distributions use their package manager. Verify <code>ngspice --version</code>, then run <code>kess test my-circuit.kess</code> on the downloaded example. To connect Claude Code, run <code>claude mcp add -s user kessetsu -- kess mcp</code>; for Cursor, VS Code, Claude Desktop, or Windsurf, configure command "kess" with args ["mcp"].</p></section></noscript>`,
  { extraCss: `<link rel="stylesheet" href="${base}assets/${installCss}" />` },
));

const reviewed = JSON.parse(readFileSync(resolve(repo, 'docs/public-documents.json'), 'utf8')).files;
const toolsCss = readdirSync(resolve(dist, 'assets')).find((file) => /^CircuitToolsPage-.*\.css$/.test(file));
if (!toolsCss) throw new Error('Circuit tools stylesheet is missing.');
const toolPages = [
  ['tools/', 'Circuit tools — Kessetsu', 'Nominal circuit sizing calculators: loaded voltage divider, RC low-pass filter, non-inverting op-amp, and Zener shunt regulator — with editable .kess source for Ngspice simulation and schematic export.', surfaces.tools()],
  ['tools/voltage-divider/', 'Loaded voltage divider — Kessetsu', 'Calculate a loaded voltage divider with standard E12/E24 resistor values, output error, currents, and power. Open the generated circuit for Ngspice simulation.', surfaces.tool('divider')],
  ['tools/rc-lowpass/', 'RC low-pass filter — Kessetsu', 'Calculate RC low-pass filter values and achieved cutoff frequency. Choose E12/E24 components and open an editable circuit for AC Ngspice simulation.', surfaces.tool('rc_lowpass')],
  ['tools/non-inverting-opamp/', 'Non-inverting op-amp — Kessetsu', 'Calculate feedback resistors, achieved gain, rail headroom, and bandwidth estimate for a non-inverting op-amp stage. Open the generated circuit for OP and AC simulation.', surfaces.tool('non_inverting_opamp')],
  ['tools/zener-regulator/', 'Zener shunt regulator — Kessetsu', 'Calculate series and load resistors, bias current, and power dissipation for a 3.3 V, 5.1 V, or 12 V Zener shunt regulator. Open the generated circuit for Ngspice simulation.', surfaces.tool('zener_regulator')],
];
for (const [route, title, description, body] of toolPages) {
  mkdirSync(resolve(dist, route), { recursive: true });
  writeFileSync(resolve(dist, route, 'index.html'), page(title, description, route,
    `${body}<noscript><p class="public-noscript">Interactive calculations need JavaScript. The equations and assumptions above remain available; you can also use the local CLI.</p></noscript>`,
    { extraCss: `<link rel="stylesheet" href="${base}assets/${toolsCss}" />` }));
}
const documents = [...reviewed.filter((file) => file === 'docs/README.md' || /^docs\/(guides|reference)\/[^/]+\.md$/.test(file)), 'CHANGELOG.md'];
const routes = new Map(documents.map((file) => [file, file === 'docs/README.md' ? 'docs/' : file === 'CHANGELOG.md' ? 'changelog/' : file.replace(/\.md$/, '/')]));
// Public example sources and their open model sidecars are downloadable on-site.
for (const file of readdirSync(resolve(repo, 'examples'), { recursive: true })) {
  const relative = file.replaceAll('\\', '/');
  if (!/(?:\.(?:kess|kessreq|lib|md|csv|ipynb)|\.kess(?:study|import|compare|sim)\.json)$/.test(relative)) continue;
  const destination = resolve(dist, 'examples', relative);
  mkdirSync(dirname(destination), { recursive: true });
  copyFileSync(resolve(repo, 'examples', relative), destination);
}
const navigationGroups = [
  ['Getting started', ['docs/README.md', 'docs/guides/tutorial.md', 'docs/guides/web-editor.md', 'docs/guides/spice-import.md', 'docs/guides/why-kessetsu.md']],
  ['AI agents & workflows', ['docs/guides/agent-workflow.md', 'docs/guides/cookbook.md', 'docs/guides/parameter-studies.md']],
  ['Research & data', ['docs/guides/research-data.md', 'docs/guides/model-fitting.md', 'docs/guides/portable-research-packages.md', 'docs/guides/python-notebooks.md', 'docs/guides/memristor-protocol.md']],
  ['Reference', documents.filter((file) => file.startsWith('docs/reference/'))],
  ['Help and updates', ['docs/guides/troubleshooting.md', 'CHANGELOG.md']],
];
const shortTitles = {
  'docs/README.md': 'Overview',
  'docs/guides/web-editor.md': 'Web Hub',
  'docs/guides/spice-import.md': 'SPICE netlists',
  'docs/guides/agent-workflow.md': 'Agent workflow (MCP & CLI)',
  'docs/guides/cookbook.md': 'Cookbook',
  'docs/guides/parameter-studies.md': 'Parameter studies',
  'docs/guides/research-data.md': 'Research data',
  'docs/guides/model-fitting.md': 'Model fitting',
  'docs/guides/portable-research-packages.md': 'Portable packages',
  'docs/guides/memristor-protocol.md': 'Memristor protocol',
  'docs/reference/supported-domain.md': 'Components and limits',
  'docs/reference/model-catalog.md': 'Device models',
  'docs/reference/cli.md': 'CLI & MCP',
  'docs/reference/language.md': 'Language',
  'docs/reference/exports.md': 'Export formats',
  'docs/reference/measurements.md': 'Measurements',
  'docs/reference/simulation-and-assertions.md': 'Simulation and assertions',
};
const titleFor = (file) => readFileSync(resolve(repo, file), 'utf8').match(/^# (.+)$/m)?.[1].trim();
function linkFor(source, href) {
  if (/^(?:https?:|mailto:|#)/i.test(href)) return href;
  if (/^[a-z][a-z\d+.-]*:/i.test(href) || href.startsWith('//')) return '#';
  const [path, fragment] = href.split('#', 2);
  const target = posix.normalize(posix.join(posix.dirname(source), path));
  if (target === 'LICENSE') return `${base}LICENSE.txt`;
  if (target.startsWith('examples/') && existsExample(target)) return `${base}${target}` + (fragment ? `#${fragment}` : '');
  return (routes.has(target) ? `${base}${routes.get(target)}` : `https://github.com/Stapimaz/Kessetsu/blob/main/${target.split('/').map(encodeURIComponent).join('/')}`) + (fragment ? `#${fragment}` : '');
}
function existsExample(target) { return existsSync(resolve(dist, target)); }
function extractDocSummary(markdown, fallback) {
  const lines = markdown.replace(/\r\n/g, '\n').split('\n');
  let inFence = false;
  const paragraph = [];
  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (/^```/.test(line)) { inFence = !inFence; continue; }
    if (inFence) continue;
    if (!line) {
      if (paragraph.length > 0) break;
      continue;
    }
    if (/^(?:#|>|[-*+]\s|\d+\.\s|\||---|===|<!--)/.test(line)) {
      if (paragraph.length > 0) break;
      continue;
    }
    paragraph.push(line);
  }
  const cleaned = paragraph.join(' ')
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/`([^`]+)`/g, '$1')
    .replace(/\*\*([^*]+)\*\*/g, '$1')
    .replace(/\*([^*]+)\*/g, '$1')
    .replace(/<[^>]+>/g, '')
    .replace(/\s+/g, ' ')
    .trim();
  if (!cleaned) return fallback;
  if (cleaned.length <= 165) return cleaned;
  return `${cleaned.slice(0, 162).replace(/\s+\S*$/, '')}…`;
}
for (const source of documents) {
  const markdown = readFileSync(resolve(repo, source), 'utf8');
  const title = markdown.match(/^# (.+)$/m)?.[1].trim();
  if (!title) throw new Error(`Public guide has no title: ${source}`);
  const summary = extractDocSummary(
    markdown,
    `${title}. Public Kessetsu documentation for Ngspice simulation, PASS/FAIL testbenches, and schematic exports.`,
  );
  const renderer = new Renderer();
  const slugs = new Map();
  const sections = [];
  renderer.heading = function ({ tokens, depth, text }) {
    const slug = text.toLowerCase().replace(/<[^>]*>/g, '').replace(/[^\p{L}\p{N}\s_-]/gu, '').trim().replace(/\s/g, '-');
    const count = slugs.get(slug) ?? 0;
    slugs.set(slug, count + 1);
    const id = slug + (count ? `-${count}` : '');
    if (depth === 2) sections.push([id, text]);
    return `<h${depth} id="${escape(id)}">${this.parser.parseInline(tokens)}</h${depth}>\n`;
  };
  // Inputs are reviewed repository documents, never circuit/user input. Escape
  // raw HTML anyway; do not enable scripts or unsafe link schemes in published docs.
  renderer.html = ({ text }) => escape(text);
  renderer.link = function ({ href, title, tokens }) {
    return `<a href="${escape(linkFor(source, href))}"${title ? ` title="${escape(title)}"` : ''}>${this.parser.parseInline(tokens)}</a>`;
  };
  const content = new Marked({ renderer, async: false }).parse(markdown);
  const route = routes.get(source);
  const navigation = navigationGroups.map(([group, files]) => `<section><h2>${escape(group)}</h2>${files.map((file) => `<a href="${base}${routes.get(file)}"${file === source ? ' aria-current="page"' : ''}>${escape(shortTitles[file] ?? titleFor(file)?.replace(/^Tutorial: .*/, 'Tutorial').replace(/ Guide$/, ''))}</a>`).join('')}</section>`).join('');
  const toc = sections.length ? `<details class="docs-toc" open><summary>On this page</summary><nav aria-label="On this page">${sections.map(([id, text]) => `<a href="#${escape(id)}">${escape(text)}</a>`).join('')}</nav></details>` : '';
  const article = content.replace(/(<h1\b[^>]*>[\s\S]*?<\/h1>)/, `$1${toc}`);
  const topics = `<nav aria-label="Documentation topics">${navigation}</nav>`;
  const body = `<main class="landing-page docs-page"><header class="landing-header"><a class="landing-wordmark" href="${base}" aria-label="Kessetsu home">${surfaces.wordmark()}</a><nav class="landing-nav" aria-label="Documentation navigation"><a href="${base}docs/">Docs</a><a href="${base}changelog/">Changelog</a><a href="${base}install/">Install CLI &amp; MCP</a><a href="${base}#editor">Web Hub</a><a href="https://github.com/Stapimaz/Kessetsu" target="_blank" rel="noreferrer">GitHub</a></nav></header><a class="docs-skip" href="#doc-content">Skip to content</a><div class="docs-layout"><aside class="docs-sidebar"><div class="docs-desktop-topics">${topics}</div><details class="docs-mobile-topics"><summary>Browse documentation topics</summary>${topics}</details></aside><article class="docs-article" id="doc-content">${article}</article></div><footer class="landing-footer"><div><strong>Kessetsu Documentation</strong><span>Local Ngspice simulation, connectivity-verified schematics &amp; PASS/FAIL testbenches</span></div><nav aria-label="Documentation footer navigation"><a href="${base}#editor">Web Hub</a><a href="${base}install/">Install CLI &amp; MCP</a><a href="${base}tools/">Calculators</a><a href="${base}changelog/">Changelog</a><a href="https://github.com/Stapimaz/Kessetsu">GitHub</a></nav></footer></main>`;
  mkdirSync(resolve(dist, route), { recursive: true });
  writeFileSync(resolve(dist, route, 'index.html'), page(
    `${title} — Kessetsu`, summary, route, body,
    { scripts: false, extraCss: `<link rel="stylesheet" href="${base}docs.css" />` },
  ));
}
const urls = ['', 'install/', ...toolPages.map(([route]) => route), ...routes.values()];
// A small agent entry point into the same reviewed public sources, not a new API.
writeFileSync(resolve(dist, 'llms.txt'), `# Kessetsu\n\nLocal circuit engineering: check, simulate with real Ngspice, test against a human-owned bench (kess test design --bench bench.kess) or .kessreq limits, render connectivity-verified schematics, share clickable Web Hub links (kess share / kessetsu_share_link), and export to KiCad/LTspice/BOM from .kess or supported SPICE netlists.\nBuilt-in catalog includes 36 semiconductor and op-amp models (LM358, TL072, BC547, BC337, BD139/BD140, TIP31C/TIP32C, LED_*, IRF9540, 1N5819, J201, plus J2N5457 alias; list them with 'kess capabilities --format json') and 4 calculators (voltage-divider, rc-lowpass, non-inverting-opamp, zener-regulator).\nBrowser tools (with auto-simulate on load and interactive schematic ΔV/I/P probing & quick-tweak) need no account. The CLI and MCP server (kess mcp, 12 tools) run locally; Kessetsu does not host your AI agent.\n\n## Start here\n- [5-minute first circuit tutorial](${origin}docs/guides/tutorial/)\n- [Flagship 4-stage amplifier bench example](${origin}examples/assignment-amplifier/README.md)\n- [Install CLI & MCP](${origin}install/)\n- [Circuit calculators](${origin}tools/)\n- [Agent design workflow](${origin}docs/guides/agent-workflow/)\n- [SPICE netlist import and direct use](${origin}docs/guides/spice-import/)\n- [Complete agent task](${origin}docs/guides/cookbook/#give-an-external-agent-a-complete-task)\n- [Language](${origin}docs/reference/language/)\n- [CLI and JSON contracts](${origin}docs/reference/cli/)\n- [Models and limits](${origin}docs/reference/model-catalog/)\n- [Exports](${origin}docs/reference/exports/)\n\nConnect through 'kess mcp' (stdio) or run 'kess capabilities --format json' to discover the installed version.\nRead actual diagnostics and assertions; compilation is not simulation, and simulation is not a hardware guarantee.\nKeep human benches and requirements (.kessreq) fixed; do not edit or relax them to make a candidate pass.\n`);
writeFileSync(resolve(dist, 'sitemap.xml'), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.map((route) => `  <url><loc>${origin}${route}</loc></url>`).join('\n')}\n</urlset>\n`);
console.log(`Public prerender PASS: landing, installation, ${toolPages.length} toolkit pages and ${documents.length} reviewed documentation pages; ${urls.length} sitemap URLs.`);
