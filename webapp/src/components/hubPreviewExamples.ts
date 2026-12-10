import powerSource from '../../../examples/power_amplifier.kess?raw';
import powerSvg from '../assets/hub-preview/power_amplifier.svg?raw';

/**
 * One example shown in the landing page's Web Hub preview. The SVG is a checked-in
 * `kess render` export of the source, and `passed`/`values` come from a real `kess test` run of
 * it; regenerate both when the source changes.
 */
export interface HubPreviewExample {
  file: string;
  source: string;
  svg: string;
  passed: string;
  values: readonly string[];
}

export const stripHeaderComments = (source: string) => source.replace(/^(?:\/\/.*\r?\n)+/, '').trim();

export const firstExample: HubPreviewExample = {
  file: 'power_amplifier.kess',
  source: stripHeaderComments(powerSource),
  svg: powerSvg,
  passed: '12 / 12',
  values: ['gain = 56.49', 'P_out = 1.995 W', 'THD = 0.022 %'],
};

/** The other examples load only once the preview is on screen, outside the landing budget. */
export const loadMoreExamples = () => import('./hubPreviewMore').then((module) => module.moreExamples);
