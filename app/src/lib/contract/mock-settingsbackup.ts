/**
 * Settings backup in the in-browser mock. No JSON import here, so node can load it.
 *
 * Off; `&settingsbackup=on` turns the plugin on with the Rust samples' copies, `empty` without a
 * copy, `running` with the game running, `folder` with a folder picked. A restore, a new copy and a
 * deletion change the lists; nothing else is kept.
 */
import type { SettingsBackupList, SettingsBackupMade, SettingsBackupOverview, SettingsComparison, SettingsCopy, SettingsCopyRef, SettingsJoystickCopy, SettingsRestored, SettingsRestoreRequest } from './settingsbackup';
import type { ChannelRef } from './types';

export interface SettingsBackupSamples {
  settings_backup_overview?: SettingsBackupOverview;
  settings_backup_lists?: Record<string, SettingsBackupList>;
  settings_backup_compare?: SettingsComparison;
  settings_backup_joysticks?: SettingsJoystickCopy | null;
}

type Fail = (code: 'invalid' | 'not-found' | 'busy' | 'stale', message: string) => never;

export function createSettingsBackupMock(s: SettingsBackupSamples, param: string | null, fail: Fail) {
  let on = param !== null && param !== 'off';
  const running = param === 'running';
  const lists = structuredClone(s.settings_backup_lists ?? {});
  if (param === 'empty') for (const l of Object.values(lists)) l.sets = [];
  let folder: string | null = param === 'folder' ? '/home/example/Sync' : null;
  /** Channels whose files are as in this copy: what a restore made of them. */
  const placed = new Map<string, string>();
  let n = 0;

  const list = (channel: ChannelRef): SettingsBackupList => {
    if (!on) return fail('invalid', 'Settings backup is off.');
    const l = lists[channel.channel];
    return l ? { ...structuredClone(l), channel, game_running: running } : fail('not-found', 'No such channel.');
  };
  const find = (r: SettingsCopyRef): SettingsCopy => {
    const c = list(r.channel).sets.find((x) => x.key === r.set)?.copies.find((x) => x.id === r.copy);
    return c ?? fail('not-found', 'This copy is not there any more.');
  };
  const add = (channel: string, reason: SettingsCopy['reason']): string => {
    const l = lists[channel];
    const now = new Date().toISOString().slice(0, 19) + 'Z';
    const id = `20270101-00000${n++}-${reason.replace('_', '-')}`;
    if (!l) return id;
    let set = l.sets[0];
    if (!set) {
      set = { key: channel, channels: [channel], copies: [] };
      l.sets = [set];
    }
    const like = set.copies[0] ?? s.settings_backup_compare?.copy;
    if (like) set.copies.unshift({ ...structuredClone(like), id, reason, time: now, taken_at: now, changed: set.copies.length ? ['user/client/0/Profiles/default/actionmaps.xml'] : [], left_out: 0, while_writing: false });
    return id;
  };
  const overview = (): SettingsBackupOverview => {
    const v = s.settings_backup_overview;
    if (!on || !v) return fail('invalid', 'Settings backup is off.');
    const newest = v.newest.flatMap((x) => {
      const copies = lists[x.set]?.sets[0]?.copies ?? [];
      return copies.length ? [{ ...x, copies: copies.length, time: copies[0]!.time }] : [];
    });
    return { ...structuredClone(v), newest, bytes: newest.length ? v.bytes : 0, folder, folder_there: folder !== null };
  };
  const compare = (from: SettingsCopyRef, into: string | null): SettingsComparison => {
    const copy = find(from);
    const v = s.settings_backup_compare ?? fail('not-found', 'This copy is not there any more.');
    const to = into ?? from.channel.channel;
    const same = placed.get(to) === from.copy;
    return {
      ...structuredClone(v),
      from,
      copy,
      into: to,
      game_running: running,
      files: v.files.map((f) => (same ? { ...f, change: 'same' as const } : { ...f })),
      stamp: `${from.copy} ${to} ${placed.get(to) ?? ''}`,
    };
  };

  return {
    get: () => on,
    set: (v: boolean) => void (on = v),
    handlers: {
      settings_backup_overview: (): SettingsBackupOverview => overview(),
      settings_backup_list: ({ req }: { req: { channel: ChannelRef } }): SettingsBackupList => list(req.channel),
      settings_backup_now: ({ req }: { req: { channel: ChannelRef | null } }): SettingsBackupMade => {
        if (!on) return fail('invalid', 'Settings backup is off.');
        const all = req.channel ? [req.channel.channel] : Object.keys(lists);
        for (const c of all) add(c, 'manual');
        return { made: all.length, same: 0, failed: 0, left_out: 0, folder_failed: false };
      },
      settings_backup_compare: ({ req }: { req: { from: SettingsCopyRef; into: string | null } }): SettingsComparison => compare(req.from, req.into),
      settings_backup_restore: ({ req }: { req: SettingsRestoreRequest }): SettingsRestored => {
        const v = compare(req.from, req.into);
        if (running) return fail('busy', `The game is running on ${v.into}: close it first. Nothing was changed.`);
        if (v.stamp !== req.stamp) return fail('stale', "The game's files changed since you were shown them. Look again. Nothing was changed.");
        const files = v.files.filter((f) => !req.files || req.files.includes(f.path));
        const written = files.filter((f) => f.change !== 'same').map((f) => f.path);
        if (!written.length) return { into: v.into, written, same: files.length, before: null, note: null };
        const copy = add(v.into, 'before_restore');
        placed.set(v.into, req.from.copy);
        return { into: v.into, written, same: files.length - written.length, before: { channel: { ...req.from.channel, channel: v.into }, set: lists[v.into]?.sets[0]?.key ?? v.into, copy }, note: null };
      },
      settings_backup_delete: ({ req }: { req: SettingsCopyRef }): SettingsBackupList => {
        find(req);
        const l = lists[req.channel.channel]!;
        for (const x of l.sets) if (x.key === req.set) x.copies = x.copies.filter((c) => c.id !== req.copy);
        l.sets = l.sets.filter((x) => x.copies.length);
        return list(req.channel);
      },
      settings_backup_open: ({ req }: { req: SettingsCopyRef }): null => {
        find(req);
        return null;
      },
      settings_backup_pick_folder: (): SettingsBackupOverview => {
        folder = '/home/example/Sync';
        return overview();
      },
      settings_backup_forget_folder: (): SettingsBackupOverview => {
        folder = null;
        return overview();
      },
      settings_backup_joysticks: ({ req }: { req: { channel: ChannelRef } }): SettingsJoystickCopy | null => {
        const v = s.settings_backup_joysticks ?? null;
        const l = list(req.channel);
        if (!v || !l.sets.some((x) => x.copies.some((c) => c.id === v.from.copy))) return null;
        return { ...structuredClone(v), from: { ...v.from, channel: req.channel } };
      },
    },
  };
}
