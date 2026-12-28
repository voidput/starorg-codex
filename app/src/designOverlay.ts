// The overlay design page (docs/plans/specs/overlay-designer.md): the fifth Vite entry, a whole
// stream overlay made in the Designer as one OBS Browser Source, served by the app on 127.0.0.1
// (app/src-tauri/src/overlay/designs.rs serves exactly this entry's files). It loads none of the
// main window's screens, no contract client and no Tauri API: it reads one event stream
// (lib/designer/designOverlay.ts), draws with the app's own panel drawing, and plays alert sounds
// only where the design's sound switch is on.
import './fonts.css';
import './panelOverlay.css';
// The bundled voice pack lines, as on the preset overlay page.
import './lib/voiceAssets';
import { mount } from 'svelte';
import DesignOverlayApp from './DesignOverlayApp.svelte';

const target = document.getElementById('design-overlay');
if (!target) throw new Error('#design-overlay missing from design-overlay.html');
export default mount(DesignOverlayApp, { target });
