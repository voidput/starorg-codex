/**
 * Settings -> Add-ons -> Packs, as a view model (docs/plans/specs/v2-content-packs.md):
 * what a pack holds in words, the preview's rows and its install button, what Remove says
 * would dangle, and the Export dialog's picks. Pure: no Svelte, no contract client, so node
 * tests import it directly.
 */
import type { PackDoc, PackExportOptions, PackExportPick, PackExportSound, PackKind, PackPreview, PackRemovePlan, PacksIndex, PackSound, PackView } from './contract/packs';

/** The kinds in the order the list shows them. */
export const KIND_ORDER: readonly PackKind[] = ['mfd', 'overlay', 'sounds', 'look', 'panel'];

export function kindLabel(k: PackKind): string {
  return k === 'sounds' ? 'Sounds' : k === 'look' ? 'Looks' : k === 'mfd' ? 'Screens' : k === 'overlay' ? 'Overlays' : 'Panels';
}

/** What a kind's switch means while it is on. */
export function kindHint(k: PackKind): string {
  if (k === 'mfd') return 'On; listed in the Designer under Screens';
  if (k === 'overlay') return 'On; listed in the Designer under Overlays';
  return k === 'sounds' ? 'On; offered in the alert sound menus' : k === 'look' ? 'On; offered in the Designer as a look' : 'On; offered in the Designer as a panel';
}

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** "1 screen, 2 sounds, 1 look, 1 panel" */
export function packSummary(p: Pick<PackView, 'sounds' | 'docs'>): string {
  const looks = p.docs.filter((d) => d.kind === 'look').length;
  const panels = p.docs.filter((d) => d.kind === 'panel').length;
  const screens = p.docs.filter((d) => d.kind === 'mfd').length;
  const overlays = p.docs.filter((d) => d.kind === 'overlay').length;
  const parts: string[] = [];
  if (screens) parts.push(plural(screens, 'screen'));
  if (overlays) parts.push(plural(overlays, 'overlay'));
  if (p.sounds.length) parts.push(plural(p.sounds.length, 'sound'));
  if (looks) parts.push(plural(looks, 'look'));
  if (panels) parts.push(plural(panels, 'panel'));
  return parts.length ? parts.join(', ') : 'Nothing this version can add';
}

/** "by Example · CC-BY-4.0 · 1.0.0" (only what the pack says). */
export function packByline(p: PackView): string {
  const bits = [p.info.author ? `by ${p.info.author}` : null, p.info.license, p.info.pack_version].filter((x): x is string => !!x);
  if (p.local) bits.push('local');
  if (p.info.legacy) bits.push('older sound pack');
  return bits.join(' · ');
}

/** An alert or event id in words: "missile_locked" -> "Missile locked". */
export function alertWords(id: string): string {
  const w = id.replace(/_/g, ' ');
  return w.charAt(0).toUpperCase() + w.slice(1);
}

export function bytesText(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

export function secondsText(ms: number): string {
  return `${(ms / 1000).toFixed(1)} s`;
}

export interface PreviewRow {
  kind: PackKind;
  label: string;
  detail: string;
  /** Sounds: the alert to play. */
  alert?: string;
  sha256: string;
}

/** Every item the pack adds, sounds first, each with what it is. */
export function previewRows(p: PackView): PreviewRow[] {
  const sounds = p.sounds.map((s: PackSound) => ({ kind: 'sounds' as const, label: alertWords(s.alert), detail: `${s.format.toUpperCase()}, ${secondsText(s.duration_ms)}`, alert: s.alert, sha256: s.sha256 }));
  const docs = [...p.docs]
    .sort((a, b) => KIND_ORDER.indexOf(a.kind) - KIND_ORDER.indexOf(b.kind) || a.name.localeCompare(b.name))
    .map((d: PackDoc) => ({ kind: d.kind, label: d.name, detail: `${d.kind === 'look' ? 'Look' : d.kind === 'mfd' ? 'Screen' : d.kind === 'overlay' ? 'Overlay' : 'Panel'}, ${bytesText(d.bytes)}`, sha256: d.sha256 }));
  // Screens and overlays first: what most packs are for.
  const whole = (d: { kind: PackKind }) => d.kind === 'mfd' || d.kind === 'overlay';
  return [...docs.filter(whole), ...sounds, ...docs.filter((d) => !whole(d))];
}

/** What the preview's main button does. */
export type InstallAction = { kind: 'install'; label: string } | { kind: 'replace'; label: string; note: string } | { kind: 'same'; label: string; note: string };

export function installAction(p: PackPreview): InstallAction {
  if (p.same) return { kind: 'same', label: 'Installed', note: `${p.pack.info.name} ${p.pack.info.pack_version} is installed already.` };
  if (p.installed !== null)
    return {
      kind: 'replace',
      label: `Replace ${p.installed}`,
      note: `${p.pack.info.name} ${p.installed} is installed. Adding ${p.pack.info.pack_version} replaces it; screens, looks and panels of the same file keep their place in your layouts.`,
    };
  return { kind: 'install', label: 'Add pack' };
}

/** The lines under the preview: what is skipped and why, unknown kinds, and that nothing turns on. */
export function previewNotes(p: PackPreview): string[] {
  const out = p.pack.skipped.map((s) => `Skipped ${s.file}: ${s.reason}`);
  if (p.unknown_kinds.length) out.push(`Not in this version: ${p.unknown_kinds.join(', ')}.`);
  // A choice kept from a removed pack comes back to life under any pack with that id: say so.
  out.push(...p.named_by);
  out.push(p.named_by.length ? 'Nothing else you use now changes: nothing is picked for you.' : 'Adding it changes nothing you use now: nothing is picked for you.');
  return out;
}

/** What is said about the list itself, and whether a clean one is offered; null: it reads. */
export function indexNote(i: PacksIndex): { text: string; kept: string } | null {
  if (i.state === 'damaged')
    return {
      text: 'The list of installed packs (packs/installed.json) could not be read, so none are shown and nothing can be added or removed. Your pack folders are untouched.',
      kept: 'No pack is on the new list: add each one again, from its file or from its folder in packs/.',
    };
  if (i.state === 'partial')
    return {
      text: `${plural(i.unread, 'pack')} on the list could not be read by this version and ${i.unread === 1 ? 'is' : 'are'} not shown: a newer version may have added ${i.unread === 1 ? 'it' : 'them'}. ${i.unread === 1 ? 'It is' : 'They are'} kept as ${i.unread === 1 ? 'it is' : 'they are'}; updating the app is the first thing to try.`,
      kept: 'The packs shown here stay on the new list; the ones that could not be read are left off it.',
    };
  return null;
}

/** The Remove dialog's sentence and its list. */
export function removeText(plan: PackRemovePlan): { description: string; dangling: string[] } {
  const what = packSummary({
    sounds: new Array(plan.sounds).fill(null) as PackSound[],
    docs: [...(new Array(plan.looks).fill({ kind: 'look' }) as PackDoc[]), ...(new Array(plan.panels).fill({ kind: 'panel' }) as PackDoc[]), ...(new Array(plan.screens).fill({ kind: 'mfd' }) as PackDoc[]), ...(new Array(plan.overlays).fill({ kind: 'overlay' }) as PackDoc[])],
  });
  return {
    description: `Removes ${plan.name} ${plan.version} and its files (${what}). Copies you made from it stay.`,
    dangling: plan.dangling,
  };
}

/** A pack id as `pack.json` needs it (the Rust rule, `manifest::valid_id`). */
export function validPackId(id: string): boolean {
  if (!/^[a-z0-9.-]{3,64}$/.test(id) || id.includes('..')) return false;
  if (!/^[a-z0-9]/.test(id) || !/[a-z0-9]$/.test(id)) return false;
  const stem = id.split('.')[0]!;
  if (/^(con|prn|aux|nul|com[0-9]|lpt[0-9])$/.test(stem)) return false;
  // The store's own names in packs/ (`store::reserved`).
  return !RESERVED_IDS.includes(id);
}

/** Names in `packs/` that are the store's own, so never a pack id (a test compares them with Rust's). */
export const RESERVED_IDS: readonly string[] = ['installed.json', 'dev'];

/** An exported pack's version: three numbers, so a later one can be told from an earlier one. */
export const PACK_VERSION = /^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$/;

/** The licences offered by name: those the community designs repository takes. "Other" is typed. */
export const LICENSES: readonly { id: string; label: string }[] = [
  { id: 'CC0-1.0', label: 'CC0 1.0: anyone may use it for anything' },
  { id: 'CC-BY-4.0', label: 'CC BY 4.0: anyone may use it, naming you' },
  { id: 'CC-BY-SA-4.0', label: 'CC BY-SA 4.0: naming you, changed copies under the same licence' },
  { id: 'MIT', label: 'MIT: anyone may use it, keeping your notice' },
];

/** The screens of a pack that a window or a display set shows: Remove says their place will read "missing". `displays`: each display's, in order. */
export function shownScreens(p: Pick<PackView, 'docs'> | undefined, shown: { main: string | null; displays: readonly (string | null)[]; sets?: readonly { name: string; entries: readonly { screen: string | null }[] }[] }): string[] {
  return (p?.docs ?? [])
    .filter((d) => d.kind === 'mfd' && d.id)
    .flatMap((d) => [
      ...(d.id === shown.main ? [`Cockpit view shows the screen "${d.name}": its place shows "missing".`] : []),
      ...shown.displays.flatMap((s, i) => (d.id === s ? [`Display ${i + 1} shows the screen "${d.name}": its place shows "missing".`] : [])),
      ...(shown.sets ?? []).flatMap((s) => (s.entries.some((e) => e.screen === d.id) ? [`The display set "${s.name}" has the screen "${d.name}": its place shows "missing".`] : [])),
    ]);
}

/** A key for one offered sound. */
export function exportKey(s: Pick<PackExportSound, 'alert' | 'source' | 'pack' | 'file'>): string {
  return `${s.alert}|${s.source}|${s.pack ?? s.file ?? ''}`;
}

/** The ticks the Export dialog opens with: own sounds on, voice-plan callouts off (spec decision). */
export function exportDefaults(o: PackExportOptions): Set<string> {
  return new Set(o.sounds.filter((s) => s.ticked).map(exportKey));
}

/** Why the picks cannot be exported now, or null. One sound per alert; `docs`: screens, looks and panels ticked. */
export function exportProblem(o: PackExportOptions, ticked: ReadonlySet<string>, id: string, name: string, docs = 0, version = '1.0.0'): string | null {
  if (!validPackId(id)) return 'The id needs 3 to 64 of a-z, 0-9, dot and dash, starting and ending with a letter or digit, and not a name the app keeps for itself.';
  if (!name.trim()) return 'A name is needed.';
  if (!PACK_VERSION.test(version.trim())) return 'The version needs three numbers, like 1.0.0.';
  const picked = o.sounds.filter((s) => ticked.has(exportKey(s)));
  if (!picked.length && !docs) return 'Tick at least one screen, sound, look or panel.';
  const seen = new Set<string>();
  for (const s of picked) {
    if (seen.has(s.alert)) return `Two sounds are ticked for ${alertWords(s.alert)}; keep one.`;
    seen.add(s.alert);
  }
  return null;
}

/** "1 sound, 2 looks" of an exported pack. */
export function exportedText(r: { sounds: number; looks: number; panels: number; screens: number; overlays: number }): string {
  return ([[r.screens, 'screen'], [r.overlays, 'overlay'], [r.sounds, 'sound'], [r.looks, 'look'], [r.panels, 'panel']] as const).filter(([n]) => n > 0).map(([n, w]) => plural(n, w)).join(', ');
}

/** The picks for `packs_export`; a voice line's bytes (base64) come from `voiceData` (the bundled file). */
export async function exportPicks(o: PackExportOptions, ticked: ReadonlySet<string>, voiceData: (pack: string, alert: string) => Promise<string | null>): Promise<PackExportPick[]> {
  const picked = o.sounds.filter((s) => ticked.has(exportKey(s)));
  return Promise.all(picked.map(async (s) => ({ alert: s.alert, source: s.source, file: s.file, pack: s.pack, data: s.source === 'voice' && s.pack ? await voiceData(s.pack, s.alert) : null })));
}

/** Bytes as base64 (a voice line for `packs_export`). */
export function toBase64(b: ArrayBuffer): string {
  const u = new Uint8Array(b);
  let s = '';
  for (let i = 0; i < u.length; i += 0x8000) s += String.fromCharCode(...u.subarray(i, i + 0x8000));
  return btoa(s);
}

/** Base64 to bytes (a pack sound from `packs_sound_data`). */
export function fromBase64(data: string): ArrayBuffer {
  const s = atob(data);
  const u = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) u[i] = s.charCodeAt(i);
  return u.buffer;
}
