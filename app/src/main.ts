import './app.css';
import { mount, type Component } from 'svelte';
import { applyTheme } from './lib/theme';
import './lib/voiceAssets';
import { isDisplayWindow } from './lib/display';

// Resolve data-theme etc. before the first paint (spec 9.2).
applyTheme();

const target = document.getElementById('app');
if (!target) throw new Error('#app missing from index.html');

// The telemetry display window (`?window=display`, docs/plans/specs/telemetry-display-window.md)
// has its own root; each root is its own chunk, so the display loads none of the other screens.
const root: Promise<{ default: Component }> = isDisplayWindow(window.location.search) ? import('./DisplayApp.svelte') : import('./App.svelte');
export default root.then(({ default: App }) => mount(App, { target }));
