/**
 * Words for a plugin that is installed as a package (docs/plans/specs/plugin-sandbox.md sections 5,
 * 13, 14 and 22): what its row says and offers in each package state, the install and update
 * question, and the question before it is removed. The backend decides everything; here is only
 * what is shown. Pure: no store, no DOM, so node tests read it (tests/pluginpackage.test.ts).
 */
import type { PluginInfo, PluginLogPick, PluginPackage, PluginPackagesInfo, PluginReview } from './contract/plugins';
import type { StatusTone } from './format';
import { sentence } from './plugins.ts';

/** What the row says instead of "Built-in" (threat model R12). */
export const SANDBOXED_TIER = 'Installed plugin (sandboxed)';
/** In place of the state while there is no package. */
export const NOT_INSTALLED = 'Not installed';

type Row = Pick<PluginInfo, 'package' | 'tier' | 'version'>;

/** There is a package on this PC, whatever its state. */
export const isInstalled = (p: Pick<PluginInfo, 'package'>): boolean => !!p.package?.installed;

/** Its row has Install in place of the switch. */
export const wantsInstall = (p: Pick<PluginInfo, 'package'>): boolean => !!p.package && !p.package.installed;

/** Its package may run: always for a built-in one. */
export const packageReady = (p: Pick<PluginInfo, 'package'>): boolean => !p.package || p.package.state === 'ready';

/** "Installed plugin (sandboxed) · version 1.2.0 · 3f3f3f3f3f3f"; a built-in one says its own tier. */
export function tierText(p: Row): string {
  const i = p.package?.installed;
  if (!p.package) return `${p.tier} · version ${p.version}`;
  return i ? `${SANDBOXED_TIER} · version ${i.version} · ${i.sha256.slice(0, 12)}` : NOT_INSTALLED;
}

export type PackageAction = 'install' | 'update' | 'remove' | 'why_stopped' | 'repair_list' | 'remove_all';

export const PACKAGE_ACTION: Record<PackageAction, string> = {
  install: 'Install',
  update: 'Update',
  remove: 'Remove',
  why_stopped: 'Why StarOrg stops a plugin',
  repair_list: 'Repair the plugin block list',
  remove_all: 'Remove all sandboxed plugins',
};

export interface PackageView {
  /** A chip while its package may not run, or null. */
  chip: { label: string; tone: StatusTone } | null;
  /** The sentence of the state; null when there is nothing to say. */
  text: string | null;
  tone: 'muted' | 'warning' | 'destructive';
  /** Things to know about a package that may run: not published, withdrawn, an update. */
  notes: { text: string; tone: 'muted' | 'warning' }[];
  actions: PackageAction[];
}

/** An update, or another copy of it, helps in these states. */
const RENEW = new Set(['blocked_by_starorg', 'not_the_published', 'withdrawn', 'older_than_published', 'below_minimum', 'key_not_known']);

/**
 * What a package's row and page say and offer. Nothing here gets round a stop: a stopped version
 * offers what replaces or removes it, and why.
 */
export function packageView(k: PluginPackage, all?: PluginPackagesInfo | null): PackageView {
  const i = k.installed;
  const out: PackageView = { chip: null, text: null, tone: 'muted', notes: [], actions: [] };
  if (k.state === 'installed_list_unreadable' || k.state === 'installed_list_not_opened') {
    out.chip = { label: 'Not running', tone: 'warning' };
    out.text = sentence(k.text);
    out.tone = 'warning';
    if (all?.list_unreadable) out.actions = ['remove_all'];
    return out;
  }
  if (!i) {
    // Stopped or held before it was ever installed: say so, offer Install only when it can work.
    if (k.state === 'not_installed') return { ...out, actions: ['install'] };
    out.chip = k.state === 'blocked_by_starorg' ? { label: 'Stopped by StarOrg', tone: 'destructive' } : { label: NOT_INSTALLED, tone: 'muted' };
    out.text = sentence(k.text);
    out.tone = k.state === 'blocked_by_starorg' ? 'destructive' : 'warning';
    if (k.state === 'blocked_by_starorg') out.actions = ['why_stopped'];
    if (all?.stop_list_damaged) out.actions = ['repair_list'];
    return out;
  }
  if (k.state !== 'ready') {
    const stopped = k.state === 'blocked_by_starorg';
    out.chip = stopped ? { label: 'Stopped by StarOrg', tone: 'destructive' } : k.state === 'changing' ? { label: 'Changing', tone: 'info' } : { label: 'Not running', tone: 'warning' };
    out.text = sentence(k.text);
    out.tone = stopped ? 'destructive' : k.state === 'changing' ? 'muted' : 'warning';
    if (stopped) out.actions.push('why_stopped');
    if (k.state === 'changing') return out;
    if (k.state === 'stop_list_unreadable' && all?.stop_list_damaged) out.actions.push('repair_list');
  }
  if (i.update && (k.state === 'ready' || RENEW.has(k.state))) {
    out.notes.push({ text: `Version ${i.update} is there. It is installed only when you choose Update.`, tone: 'muted' });
    out.actions.unshift('update');
  }
  if (!i.listed) out.notes.push({ text: 'Not published: this copy came from a file and is not on the official list.', tone: 'warning' });
  if (i.yanked) out.notes.push({ text: 'StarOrg has withdrawn this version. It goes on running; update it when a newer one is there.', tone: 'warning' });
  if (i.not_offered) out.notes.push({ text: 'The official list no longer offers this plugin.', tone: 'muted' });
  out.actions.push('remove');
  return out;
}

// ---- The install and update question ----------------------------------------------------------------

/** What the app asks for as long as a plugin that can send is installed; it has no switch of its own. */
export const ASKS_GITHUB = 'While it is installed, StarOrg Codex asks GitHub at each start and every 6 hours whether StarOrg has stopped the plugin. This cannot be switched off on its own, whatever "Check for updates" says; removing the plugin ends it.';

const DROPPED: Record<string, string> = {
  net: 'the internet',
  user_origin: 'the address you enter',
  shared: 'your live data',
  team: 'showing a team',
  sign_in: 'opening your browser for a sign-in',
  secrets: 'keeping a sign-in',
  log: "the game's log",
  storage: 'saved values',
  data: 'a database',
  memory: 'extra memory',
  content: 'cockpit content',
  values: 'live values',
};

const CONTENT: Record<string, string> = { looks: 'Theme', panels: 'Widget', mfds: 'Layout' };
const CHANGE: Record<string, string> = { new: 'new', changed: 'changed', gone: 'removed' };

export interface InstallModel {
  title: string;
  /** "Version 1.2.0, published. It replaces version 1.1.0." */
  version: string;
  /** The published one, or the warning that it is not. */
  standing: { text: string; ok: boolean };
  /** The boxed line above all others. */
  louder: string | null;
  lines: { text: string; more: boolean }[];
  /** Any of the lines is new against the installed version. */
  asksMore: boolean;
  dropped: string | null;
  content: string[];
  levels: { pick: PluginLogPick; label: string; text: string | null; louder: string | null }[];
  /** An update ends what runs. */
  ends: string | null;
  confirm: string;
}

const LEVEL: Record<PluginLogPick, string> = { off: 'Nothing', events: 'Game events only', redacted: 'The log, with sign-in data and addresses removed', raw: 'The complete log' };

/** The question before a package is installed; `ends`: what an update of this plugin ends. */
export function installModel(r: PluginReview, ends: string | null = null): InstallModel {
  const lines = Array.isArray(r.lines) ? r.lines : [];
  const dropped = (Array.isArray(r.dropped) ? r.dropped : []).map((d) => DROPPED[d] ?? d);
  const content = Array.isArray(r.content) ? r.content : [];
  const update = !!r.previous;
  return {
    title: update ? `Update ${r.name}?` : `Install ${r.name}?`,
    version: `Version ${r.version}${update ? `. It replaces version ${r.previous}` : ''}.`,
    standing: { text: sentence(r.standing_text), ok: r.standing === 'published' },
    louder: r.louder,
    lines: lines.map((l) => ({ text: l.text, more: update && l.more })),
    asksMore: update && lines.some((l) => l.more),
    dropped: update && dropped.length ? `It no longer asks for: ${dropped.join(', ')}.` : null,
    content: content.filter((c) => c.change !== 'same' || !update).map((c) => `${CONTENT[c.kind] ?? c.kind}: ${c.name}${update && CHANGE[c.change] ? ` (${CHANGE[c.change]})` : ''}`),
    levels: (Array.isArray(r.levels) ? r.levels : []).map((l) => ({ pick: l.pick, label: LEVEL[l.pick] ?? l.pick, text: l.text, louder: l.louder })),
    ends: update ? ends : null,
    confirm: update ? 'Update' : 'Install',
  };
}

// ---- Removing it ------------------------------------------------------------------------------------

/** What it saved on this PC: the answer has no default. */
export const KEEP_SAVED = 'Keep what it saved, for a later install';
export const DELETE_SAVED = 'Delete what it saved';

/** `12.5 KiB`; rounded up. */
export function bytesText(n: number): string {
  if (n < 1024) return `${n} bytes`;
  const [unit, name] = n >= 1 << 30 ? [1 << 30, 'GiB'] : n >= 1 << 20 ? [1 << 20, 'MiB'] : [1 << 10, 'KiB'];
  const tenths = Math.ceil((n * 10) / unit);
  return `${tenths % 10 ? (tenths / 10).toFixed(1) : tenths / 10} ${name}`;
}
