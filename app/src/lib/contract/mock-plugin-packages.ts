/**
 * Sandboxed plugins in the in-browser mock (`&plugins=packages`; no shipped build has one): the
 * Rust samples' rows, and the commands with the backend's rules in small. The system dialogs of
 * the app are left out: a review is answered yes at once. No JSON import here, as in
 * mock-plugins.ts.
 */
import type * as T from './types';

const REFUSED = { code: 'invalid', message: 'not available in this version of the app' };
const LEVELS: T.PluginLogPick[] = ['off', 'events', 'redacted', 'raw'];

/** The Rust samples behind the scenario. */
export interface PackagesSamples {
  /** `plugins_list_packages`. */
  list: T.PluginList;
  /** `plugin_review`: a first install. */
  review: T.PluginReview;
  /** `plugin_review_update`. */
  update: T.PluginReview;
  kept: T.PluginKeptData;
  /** `plugin_values`. */
  values?: T.PluginValueSource[];
}

/** `samples` undefined: every command answers as a build without sandboxed plugins. */
export function createPackagesMock(rows: () => T.PluginInfo[], now: () => T.PluginList, samples: PackagesSamples | undefined) {
  let kept: T.PluginKeptItem[] = structuredClone(samples?.kept.items ?? []);
  let waiting: T.PluginReview | null = null;
  let tickets = 1;

  const row = (id: string) => {
    if (!samples) throw REFUSED;
    const p = rows().find((x) => x.id === id && x.package);
    if (!p?.package) throw { code: 'invalid', message: 'This version of StarOrg Codex does not know this plugin. Update the app.' };
    return { p, k: p.package };
  };
  const installed = (id: string) => {
    const { p, k } = row(id);
    if (!k.installed) throw { code: 'invalid', message: 'the plugin is not installed' };
    return { p, k, i: k.installed };
  };
  const show = (r: T.PluginReview): T.PluginReview => {
    waiting = { ...structuredClone(r), ticket: tickets++ };
    return structuredClone(waiting);
  };
  const keptData = (): T.PluginKeptData => ({ items: structuredClone(kept) });

  return {
    plugin_review_index: ({ req }: { req: { id: string } }): T.PluginReview => {
      const { p, k } = row(req.id);
      if (k.installed && !k.installed.update) throw { code: 'invalid', message: 'There is no newer version.' };
      const r = k.installed ? samples!.update : samples!.review;
      return show({ ...r, id: p.id, name: p.name, origin: 'index', ...(k.installed ? { previous: k.installed.version, version: k.installed.update! } : {}) });
    },
    plugin_review_file: (): T.PluginReview | null => {
      if (!samples) throw REFUSED;
      return show(samples.review);
    },
    plugin_review_cancel: ({ req }: { req: { ticket: number } }): null => {
      if (waiting?.ticket === req.ticket) waiting = null;
      return null;
    },
    plugin_install: ({ req }: { req: T.PluginInstallRequest }): T.PluginList => {
      const r = waiting?.ticket === req.ticket ? waiting : null;
      waiting = null;
      if (!r) throw { code: 'stale', message: 'This review is over. Start again.' };
      if (r.levels.length > 0 !== (req.log !== undefined)) throw { code: 'needs-decision', message: "Pick what this plugin may read of the game's log." };
      const { p, k } = row(r.id);
      const asked = r.levels.at(-1)?.pick;
      k.state = 'ready';
      k.text = '';
      k.installed = {
        version: r.version,
        sha256: r.sha256,
        key_id: r.key_id,
        origin: r.origin,
        listed: r.standing === 'published',
        installed_at: '2026-12-29T12:00:00Z',
        update: null,
        not_offered: false,
        yanked: false,
        grants: k.installed?.grants ?? [],
        log: k.installed?.log ?? (asked && req.log ? { now: req.log, asked } : null),
        memory: k.installed?.memory ?? null,
        content: k.installed?.content ?? { looks: 0, panels: 0, mfds: 0 },
        data: k.installed?.data ?? null,
        saved_bytes: k.installed?.saved_bytes ?? kept.find((x) => x.id === r.id)?.bytes ?? 0,
      };
      p.version = r.version;
      kept = kept.filter((x) => x.id !== r.id);
      return now();
    },
    plugin_set_log: ({ req }: { req: { id: string; log: T.PluginLogPick } }): T.PluginList => {
      const { i } = installed(req.id);
      if (!i.log || LEVELS.indexOf(req.log) > LEVELS.indexOf(i.log.asked)) throw { code: 'invalid', message: 'This plugin does not ask for that.' };
      i.log.now = req.log;
      return now();
    },
    plugin_set_data_limit: ({ req }: { req: { id: string; bytes: number } }): T.PluginList => {
      const { i } = installed(req.id);
      if (!i.data) throw { code: 'invalid', message: 'This plugin does not ask for that.' };
      i.data.limit = Math.max(i.data.used, Math.min(req.bytes, i.data.asked));
      return now();
    },
    plugin_delete_data: ({ req }: { req: { id: string } }): T.PluginList => {
      const { i } = installed(req.id);
      if (i.data) {
        i.saved_bytes = Math.max(0, i.saved_bytes - i.data.used);
        Object.assign(i.data, { used: 0, state: 'new' });
      }
      return now();
    },
    plugin_start_empty: ({ req }: { req: { id: string } }): T.PluginList => {
      const { i } = installed(req.id);
      if (i.data?.state === 'damaged') Object.assign(i.data, { used: 0, state: 'new' });
      return now();
    },
    plugin_uninstall: ({ req }: { req: { id: string; saved: T.PluginSavedAnswer } }): T.PluginList => {
      const { p, k, i } = installed(req.id);
      if (req.saved === 'keep' && i.saved_bytes) kept.push({ id: p.id, bytes: i.saved_bytes });
      k.installed = null;
      k.state = 'not_installed';
      k.text = 'not installed';
      p.enabled = false;
      p.state = { state: 'off' };
      p.activity = null;
      return now();
    },
    plugins_remove_all: (): T.PluginList => {
      throw samples ? { code: 'invalid', message: 'The list of installed plugins reads. Nothing was removed.' } : REFUSED;
    },
    plugins_repair_stop_list: (): T.PluginList => {
      throw samples ? { code: 'invalid', message: 'The plugin block list on this PC is not damaged. Nothing was changed.' } : REFUSED;
    },
    plugins_kept_data: (): T.PluginKeptData => {
      if (!samples) throw REFUSED;
      return keptData();
    },
    plugin_delete_kept: ({ req }: { req: { id: string } }): T.PluginKeptData => {
      if (!samples) throw REFUSED;
      if (!kept.some((x) => x.id === req.id)) throw { code: 'invalid', message: 'This is not the data of a removed plugin.' };
      kept = kept.filter((x) => x.id !== req.id);
      return keptData();
    },
    // The samples' declarations, for the plugins that are installed now.
    plugin_values: (): T.PluginValueSource[] =>
      structuredClone(samples?.values ?? []).map((s) => {
        const on = !!rows().find((x) => x.id === s.id)?.package?.installed;
        return { ...s, installed: on, values: on ? s.values : [] };
      }),
  };
}
