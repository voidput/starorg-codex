/**
 * The bundled voice pack lines as URLs (Vite emits each `.ogg` as an asset of the entry that
 * imports this: the app's windows, the paired page and the stream overlay page, so LAN view
 * and the overlay serve them by exact route from the build manifest like their other files).
 * Imported by `main.ts`, `remote.ts` and `overlay.ts` only: node tests never load it
 * (import.meta.glob is Vite's).
 */
import { setVoiceUrl } from './alertSound.ts';

const URLS = import.meta.glob('../assets/voice/*/*.ogg', { query: '?url', import: 'default', eager: true }) as Record<string, string>;

setVoiceUrl((pack, rule) => (/^[a-z0-9_]{1,48}$/.test(pack) && /^[a-z0-9_]{1,48}$/.test(rule) ? (URLS[`../assets/voice/${pack}/${rule}.ogg`] ?? null) : null));
