// The stream overlay page (docs/plans/specs/obs-overlay.md): the third Vite entry, served by
// the app on 127.0.0.1 to an OBS Browser Source (app/src-tauri/src/overlay.rs serves exactly
// this entry's files). It loads none of the main window's screens, no contract client and no
// Tauri API: it reads one event stream (lib/overlay/stream.ts) and draws, and plays alert
// sounds only where the app's "Play alert sounds in the overlay" is on.
import './overlay.css';
// The bundled voice pack lines, for an overlay that plays alert sounds (lib/overlay/sound.ts):
// served by exact route from this entry's own build manifest, like the page's other files.
import './lib/voiceAssets';
import { mount } from 'svelte';
import OverlayApp from './OverlayApp.svelte';

const target = document.getElementById('overlay');
if (!target) throw new Error('#overlay missing from overlay.html');
export default mount(OverlayApp, { target });
