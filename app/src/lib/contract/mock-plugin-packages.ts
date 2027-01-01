/**
 * Sandboxed plugins in the in-browser mock (`&plugins=packages`; no shipped build has one): the
 * Rust samples' rows, and the commands with the backend's rules in small. The system dialogs of
 * the app are left out: a review is answered yes at once. No JSON import here, as in
 * mock-plugins.ts.
 */
import type * as T from './types';
import { MAX_KEY_LABEL, rowName } from '../pluginPackages.ts';
import { isPrivateSlot } from '../plugins.ts';

const REFUSED = { code: 'invalid', message: 'not available in this version of the app' };
const LEVELS: T.PluginLogPick[] = ['off', 'events', 'redacted', 'raw'];

/** The Rust samples behind the scenario. */
export interface PackagesSamples {
  /** What a plugin is called once its package can be read again, by row. */
  names?: Record<string, string>;
  /** A sign-in never comes back from the browser. */
  no_answer?: boolean;
  /** The next sign-in ends like this. */
  sign_in_ends?: 'refused' | 'failed';
  /** `plugins_list_packages`. */
  list: T.PluginList;
  /** `plugin_review`: a first install. */
  review: T.PluginReview;
  /** `plugin_review_update`. */
  update: T.PluginReview;
  kept: T.PluginKeptData;
  /** `plugin_values`. */
  values?: T.PluginValueSource[];
  /** `private_keys`. */
  keys?: T.PrivateKeys;
  /** The same once the password store answers: what `private_keys_retry` finds. */
  keys_back?: T.PrivateKeys;
}

/** The host of what the user typed, roughly as `ServerAddress::parse` (crates/starorg-plugin-net/src/server.rs) takes it. */
function hostOf(text: string): string {
  const m = /^(?:https:\/\/)?([a-z0-9.-]+\.[a-z][a-z0-9-]+)(?::443)?(?:[/?#].*)?$/i.exec(text.trim());
  if (!m || /\.(invalid|localhost|local)$/i.test(m[1]!)) throw { code: 'invalid', message: 'That is no address of a server on the internet. It looks like https://codex.example.org.' };
  return m[1]!.toLowerCase();
}

/** `samples` undefined: every command answers as a build without sandboxed plugins. */
export function createPackagesMock(rows: () => T.PluginInfo[], now: () => T.PluginList, samples: PackagesSamples | undefined, onflag?: (name: 'list_unreadable' | 'stop_list_damaged') => void) {
  let kept: T.PluginKeptItem[] = structuredClone(samples?.kept.items ?? []);
  let waiting: T.PluginReview | null = null;
  let tickets = 1;
  const keys: T.PrivateKeys | undefined = structuredClone(samples?.keys);
  const ownKeys = (): T.PrivateKeys => {
    if (!keys) throw REFUSED;
    return keys;
  };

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
  /** Its row is empty again; what it saved is listed as kept when that was the answer. */
  const remove = (id: string, saved: T.PluginSavedAnswer) => {
    const { p, k } = row(id);
    if (saved === 'keep' && k.installed?.saved_bytes) kept.push({ id: p.id, bytes: k.installed.saved_bytes });
    Object.assign(k, { installed: null, signed_in: false, sign_in_phase: 'none', needs_address: false, state: 'not_installed', text: 'not installed' });
    Object.assign(p, { name: isPrivateSlot(p) ? rowName([], p.id) : p.name, enabled: false, state: { state: 'off' }, activity: null });
    for (const x of keys?.plugins ?? []) if (x.slot === id) Object.assign(x, { installed: false, address: null });
  };
  /** A damaged list is good again. */
  const flag = (name: 'list_unreadable' | 'stop_list_damaged') => {
    samples!.list.packages![name] = false;
    onflag?.(name);
  };
  /** What stopped it is gone: it runs again by itself. */
  const goOn = (p: T.PluginInfo) => {
    Object.assign(p.package!, { state: 'ready', text: '' });
    p.name = samples?.names?.[p.id] ?? p.name;
    if (p.enabled) Object.assign(p, { state: { state: 'running' }, activity: 'Connected' });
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
      p.name = r.name;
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
        grants: k.installed?.grants ?? r.lines.map((l) => ({ net: 'net:api.example.org', storage: 'storage:65536' })[l.kind] ?? l.kind).concat(req.log && req.log !== 'off' ? [`log:${req.log}`] : []),
        log: k.installed?.log ?? (asked && req.log ? { now: req.log, asked } : null),
        memory: k.installed?.memory ?? null,
        content: k.installed?.content ?? { looks: 0, panels: 0, mfds: 0, overlays: 0 },
        data: k.installed?.data ?? null,
        saved_bytes: k.installed?.saved_bytes ?? kept.find((x) => x.id === r.id)?.bytes ?? 0,
      };
      p.version = r.version;
      if (r.private && keys) {
        // A new maker's key goes on the list with their first plugin.
        if (r.private.new_maker && !keys.keys.some((x) => x.key_id === r.key_id)) keys.keys.push({ key_id: r.key_id, label: r.private.label, added_at: '2026-12-29T12:00:00Z' });
        const address = k.installed.grants.includes('user_server') ? (keys.plugins.find((x) => x.slot === r.id)?.address ?? null) : null;
        k.needs_address = k.installed.grants.includes('user_server') && !address;
        keys.plugins = keys.plugins.filter((x) => x.slot !== r.id);
        keys.plugins.push({ slot: r.id, own_id: r.private.own_id, key_id: r.key_id, installed: true, address });
      }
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
    plugin_set_address: ({ req }: { req: { id: string; address: string | null } }): T.PluginList => {
      const { k, i } = installed(req.id);
      const own = keys?.plugins.find((x) => x.slot === req.id);
      if (!own || !i.grants.includes('user_server')) throw { code: 'invalid', message: 'This plugin does not ask for that.' };
      const host = req.address === null ? null : hostOf(req.address);
      if (host !== own.address) {
        own.address = host;
        Object.assign(k, { needs_address: !host, signed_in: false, sign_in_phase: 'none' });
      }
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
    // The browser is left out: a press is a sign-in that went through, or with `no_answer` one nobody finishes.
    plugin_sign_in: ({ req }: { req: { id: string } }): T.PluginList => {
      const { p, k, i } = installed(req.id);
      if (!p.enabled || k.state !== 'ready' || !i.grants.includes('sign_in'))
        throw { code: 'invalid', message: 'The plugin does not run, or does not sign in anywhere. Turn it on, then press Connect.' };
      if (k.needs_address) throw { code: 'invalid', message: 'Enter the address of your server first, then press Connect.' };
      if (samples?.no_answer) k.sign_in_phase = 'waiting';
      else if (samples?.sign_in_ends) k.sign_in_phase = samples.sign_in_ends;
      else Object.assign(k, { signed_in: true, sign_in_phase: 'none' });
      return now();
    },
    plugin_sign_out: ({ req }: { req: { id: string } }): T.PluginList => {
      Object.assign(row(req.id).k, { signed_in: false, sign_in_phase: 'none' });
      return now();
    },
    plugin_uninstall: ({ req }: { req: { id: string; saved: T.PluginSavedAnswer } }): T.PluginList => {
      installed(req.id);
      remove(req.id, req.saved);
      return now();
    },
    plugins_remove_all: (): T.PluginList => {
      if (!samples) throw REFUSED;
      if (!samples.list.packages?.list_unreadable) throw { code: 'invalid', message: 'The list of installed plugins reads. Nothing was removed.' };
      for (const p of rows()) if (p.package?.installed) remove(p.id, 'keep');
      flag('list_unreadable');
      return now();
    },
    plugins_repair_stop_list: (): T.PluginList => {
      if (!samples) throw REFUSED;
      if (!samples.list.packages?.stop_list_damaged) throw { code: 'invalid', message: 'The plugin block list on this PC is not damaged. Nothing was changed.' };
      flag('stop_list_damaged');
      for (const p of rows()) if (p.package?.state === 'stop_list_unreadable') goOn(p);
      return now();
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
    private_keys: (): T.PrivateKeys => structuredClone(ownKeys()),
    private_keys_retry: (): T.PluginList => {
      const k = ownKeys();
      if (samples!.keys_back && (k.state === 'no_keyring' || k.state === 'not_opened')) {
        Object.assign(k, structuredClone(samples!.keys_back));
        for (const p of rows()) if (p.package && /^(needs_keyring|private_keys_not_opened)$/.test(p.package.state)) goOn(p);
      }
      return now();
    },
    private_key_add: ({ req }: { req: { key: string; label: string } }): T.PluginList => {
      const k = ownKeys();
      let text = req.key.trim();
      // The file the signing command writes is the text once more in base64.
      try {
        if (atob(text).startsWith('untrusted comment:')) text = atob(text).trim();
      } catch {
        /* not wrapped */
      }
      const line = text.split('\n').at(-1)!.trim();
      if (!/^RW[A-Za-z0-9+/]{54}$/.test(line)) throw { code: 'invalid', message: 'This is not a minisign public key.' };
      if (!req.label.trim()) throw { code: 'invalid', message: 'Give the key a name.' };
      if (k.keys.length >= k.max_keys) throw { code: 'invalid', message: 'There is no room for another key. Remove one first.' };
      // The key's id is the 8 bytes after the 2 that name the algorithm, last byte first.
      const id = [...atob(line).slice(2, 10)].reverse().map((c) => c.charCodeAt(0).toString(16).padStart(2, '0'));
      k.keys.push({ key_id: id.join('').toUpperCase(), label: [...req.label.trim()].slice(0, MAX_KEY_LABEL).join(''), added_at: '2026-12-29T12:00:00Z' });
      return now();
    },
    private_key_remove: ({ req }: { req: { key_id: string; saved: T.PluginSavedAnswer } }): T.PluginList => {
      const k = ownKeys();
      if (!k.keys.some((x) => x.key_id === req.key_id)) throw { code: 'invalid', message: 'This key is not in the list.' };
      k.keys = k.keys.filter((x) => x.key_id !== req.key_id);
      for (const p of k.plugins.filter((x) => x.key_id === req.key_id && x.installed)) {
        p.installed = false;
        // A list without the private rows has only the key's own record of it.
        if (rows().some((x) => x.id === p.slot && x.package)) remove(p.slot, req.saved);
      }
      return now();
    },
    private_keys_start_anew: ({ req }: { req: { saved: T.PluginSavedAnswer } }): T.PluginList => {
      const k = ownKeys();
      if (k.state !== 'unreadable') throw { code: 'invalid', message: 'The list of keys reads. Nothing was changed.' };
      for (const p of rows()) if (p.package?.installed?.origin === 'private') remove(p.id, req.saved);
      Object.assign(k, { state: 'ok', text: '', nobodys_data: false, keys: [], plugins: [] });
      return now();
    },
  };
}
