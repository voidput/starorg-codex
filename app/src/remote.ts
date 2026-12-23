// LAN view's paired page (docs/plans/specs/telemetry-lan-view.md): the second Vite entry,
// served by the PC to the player's own phone or tablet (app/src-tauri/src/lan/assets.rs serves
// exactly this entry's files). It loads none of the main window's screens.
//
// `?backend=mock` (headless renders, scripts/render-remote.cjs): the in-browser mock instead of
// the PC, paired already; `&pair=1` shows the pairing screen instead.
import './app.css';
import { mount } from 'svelte';
import { applyTheme } from './lib/theme';
import './lib/voiceAssets';
import RemoteApp from './RemoteApp.svelte';

applyTheme();

const target = document.getElementById('app');
if (!target) throw new Error('#app missing from remote.html');
export default mount(RemoteApp, { target });
