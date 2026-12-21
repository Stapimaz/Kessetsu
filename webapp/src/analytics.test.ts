import { afterEach, describe, expect, it, vi } from 'vitest';
import { analyticsEnabled, countEvent, countPage } from './analytics';

describe('optional anonymous counting', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('sends nothing unless the deployment configured an endpoint', () => {
    const sendBeacon = vi.fn(() => true);
    const fetchSpy = vi.fn(() => Promise.resolve(new Response()));
    vi.stubGlobal('navigator', { sendBeacon, doNotTrack: '0' });
    vi.stubGlobal('fetch', fetchSpy);

    expect(analyticsEnabled).toBe(false);
    countPage('/');
    countEvent('simulation-succeeded');
    countEvent('manual-simulation-run');
    countEvent('example-switched');
    countEvent('spice-converted');
    countEvent('share-copied');

    expect(sendBeacon).not.toHaveBeenCalled();
    expect(fetchSpy).not.toHaveBeenCalled();
  });
});
