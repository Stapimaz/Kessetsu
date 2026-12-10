import gainSource from '../../../examples/gain_stage.kess?raw';
import gainSvg from '../assets/hub-preview/gain_stage.svg?raw';
import bridgeSource from '../assets/hub-preview/wheatstone_bridge.kess?raw';
import bridgeSvg from '../assets/hub-preview/wheatstone_bridge.svg?raw';
import { type HubPreviewExample, stripHeaderComments } from './hubPreviewExamples';

export const moreExamples: readonly HubPreviewExample[] = [
  {
    file: 'wheatstone_bridge.kess',
    source: stripHeaderComments(bridgeSource),
    svg: bridgeSvg,
    passed: '5 / 5',
    values: ['V(A) = 6.000 V', 'V(B) = 5.500 V', 'V(A,B) = 500 mV'],
  },
  {
    file: 'gain_stage.kess',
    source: stripHeaderComments(gainSource),
    svg: gainSvg,
    passed: '7 / 7',
    values: ['gain = 9.999', 'bandwidth = 100 kHz', 'clipping = 0 %'],
  },
];
