// Optional anonymous counts (GoatCounter, no cookies).
//
// Disabled unless the deployment sets VITE_GOATCOUNTER_ENDPOINT at build time
// (for example https://kessetsu.goatcounter.com/count). Only a page path or one
// of the fixed event names below is ever sent: never circuit source, model
// files, results or anything typed by the user. Do Not Track and Global
// Privacy Control are honored.

// `import.meta.env` is absent when the public pages are prerendered outside Vite.
const endpoint = (import.meta.env?.VITE_GOATCOUNTER_ENDPOINT as string | undefined)?.trim() ?? '';

export const analyticsEnabled = /^https:\/\/[a-z0-9.-]+\/count$/i.test(endpoint);

export type CountedEvent =
  | 'editor-opened'
  | 'simulation-succeeded'
  | 'manual-simulation-run'
  | 'example-switched'
  | 'spice-converted'
  | 'share-copied'
  | 'export-downloaded'
  | 'agent-task-copied';

const sentThisSession = new Set<string>();

function optedOut(): boolean {
  const nav = globalThis.navigator as (Navigator & { globalPrivacyControl?: boolean }) | undefined;
  return nav?.doNotTrack === '1' || nav?.globalPrivacyControl === true;
}

function send(parameters: Record<string, string>): void {
  if (!analyticsEnabled || optedOut()) return;
  const url = `${endpoint}?${new URLSearchParams({ ...parameters, rnd: Math.random().toString(36).slice(2) })}`;
  try {
    if (!globalThis.navigator?.sendBeacon?.(url)) {
      void fetch(url, { method: 'POST', mode: 'no-cors', keepalive: true, credentials: 'omit' }).catch(() => undefined);
    }
  } catch {
    // Counting must never affect the application.
  }
}

/** Counts one view of a public route, once per page load. */
export function countPage(path: string): void {
  const key = `page:${path}`;
  if (sentThisSession.has(key)) return;
  sentThisSession.add(key);
  send({ p: path });
}

/** Counts a milestone at most once per page load. */
export function countEvent(name: CountedEvent): void {
  const key = `event:${name}`;
  if (sentThisSession.has(key)) return;
  sentThisSession.add(key);
  send({ p: name, e: 'true' });
}
