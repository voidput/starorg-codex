/**
 * A signal's name in words, apart from the lists the editor offers (catalog.ts). Pure.
 */
import { isPcId, pcLabel } from './pcValues.ts';
import { isPluginId } from './pluginValues.ts';
import { isSentId } from './sent.ts';

const WORD_FIX: Readonly<Record<string, string>> = { ifcs: 'IFCS', g: 'G', qt: 'QT', esp: 'ESP', vtol: 'VTOL', fps: 'FPS', id: 'id' };

/** "ship.fuel.hydrogen" -> "Fuel hydrogen"; "control.ifcs.g_safe" -> "IFCS g safe"; "plugin.feed.queue" -> "Queue" (its group or its panel says whose). */
export function signalWords(id: string): string {
  if (isPcId(id)) return pcLabel(id);
  if (isSentId(id)) return `${signalWords(id.replace('.sent.', '.'))}, last sent`;
  const parts = id.split('.').slice(isPluginId(id) ? 2 : 1).join(' ').split(/[_ ]+/).filter(Boolean);
  const words = parts.map((w) => WORD_FIX[w] ?? w);
  const s = words.join(' ');
  return s ? s[0]!.toUpperCase() + s.slice(1) : id;
}
