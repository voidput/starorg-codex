import { defineConfig, searchForWorkspaceRoot } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { fileURLToPath } from 'node:url';

// Tauri expects a fixed dev port and no clearing of its own output (tauri.conf.json devUrl).
export default defineConfig({
  plugins: [tailwindcss(), svelte()],
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: '127.0.0.1',
    // About dialog (AboutDialog.svelte) imports these two files from the repo root.
    fs: { allow: [searchForWorkspaceRoot(process.cwd()), '../LICENSE', '../THIRD_PARTY_NOTICES.md'] },
  },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    target: 'es2022',
    // Fonts are self-hosted and bundled; never inline them as data: URIs (CSP font-src 'self').
    assetsInlineLimit: 0,
    // One local bundle read from disk by the webview (no network): ~150 kB gzip is fine.
    chunkSizeWarningLimit: 800,
    // Six entries: the app's window, LAN view's paired page (remote.html), the stream
    // overlay page (overlay.html), the panel overlay page (panel-overlay.html), the overlay design
    // page (design-overlay.html) and the game overlay's window (game-overlay.html). The PC serves the
    // paired page's and the overlay pages' files by
    // exact route from this manifest (src-tauri/src/lan/assets.rs, src-tauri/src/served_assets.rs),
    // so the window's own chunks are never served to a device or to OBS.
    rollupOptions: {
      input: {
        main: fileURLToPath(new URL('./index.html', import.meta.url)),
        remote: fileURLToPath(new URL('./remote.html', import.meta.url)),
        overlay: fileURLToPath(new URL('./overlay.html', import.meta.url)),
        // The panel overlay page (panel-overlay.html; src-tauri/src/overlay/panels.rs).
        panelOverlay: fileURLToPath(new URL('./panel-overlay.html', import.meta.url)),
        // The overlay design page (design-overlay.html; src-tauri/src/overlay/designs.rs).
        designOverlay: fileURLToPath(new URL('./design-overlay.html', import.meta.url)),
        // The window over the game (game-overlay.html; src-tauri/src/game_overlay/): never served.
        gameOverlay: fileURLToPath(new URL('./game-overlay.html', import.meta.url)),
      },
    },
    manifest: 'remote-manifest.json',
  },
});
