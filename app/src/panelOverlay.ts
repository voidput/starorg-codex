// The panel overlay page (docs/plans/specs/v2-panel-designer.md 7): the fourth Vite entry, one
// of the user's panels as an OBS Browser Source, served by the app on 127.0.0.1
// (app/src-tauri/src/overlay/panels.rs serves exactly this entry's files). It loads none of the
// main window's screens, no contract client and no Tauri API: it reads one event stream
// (lib/designer/panelStream.ts) and draws with the app's own panel drawing (PanelBody.svelte).
import './fonts.css';
import './panelOverlay.css';
import { mount } from 'svelte';
import PanelOverlayApp from './PanelOverlayApp.svelte';

const target = document.getElementById('panel-overlay');
if (!target) throw new Error('#panel-overlay missing from panel-overlay.html');
export default mount(PanelOverlayApp, { target });
