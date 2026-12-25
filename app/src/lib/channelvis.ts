/**
 * Which channels the app shows (display only: nothing is deleted, launch hooks and auto re-apply
 * are untouched). A non-LIVE channel (HOTFIX, PTU, EPTU, TECH-PREVIEW, ...) whose game version is
 * lower than LIVE's is an old leftover install: hidden from the channel switcher, Home's other
 * channels and the channel pickers unless Settings > "Show older channels" is on.
 *
 * A HOTFIX with LIVE's own version and build is the same game twice: hidden too, until one of the
 * two moves on.
 *
 * Compared on the numeric dotted game version (4.10.0 < 5.0.0). Only when both versions are equal
 * the build number (Data.RequestedP4ChangeNum, one counter across all branches) breaks the tie;
 * a test channel (PTU, EPTU, ...) of an equal build is shown. Unknown version or build on either side: shown.
 */

/** What this needs of a ChannelSummary (lib/contract/types.ts). */
export interface VisChannel {
  channel: string;
  build: { game_version: string | null; change: number | null };
}

/** A hidden channel with the versions that hid it (for Settings' note). */
export interface HiddenChannel {
  channel: string;
  version: string;
  change: number | null;
  /** LIVE's game version and build. */
  live: string;
  liveChange: number | null;
}

const LIVE = 'LIVE';

const isLive = (c: VisChannel) => c.channel.trim().toUpperCase() === LIVE;
const isHotfix = (c: VisChannel) => c.channel.trim().toUpperCase() === 'HOTFIX';

/** "4.10.0" -> [4, 10, 0]; null when it is not a numeric dotted version. */
function parts(v: string | null | undefined): number[] | null {
  const t = v?.trim();
  if (!t || !/^\d+(\.\d+)*$/.test(t)) return null;
  return t.split('.').map(Number);
}

/** -1 / 0 / 1 like a sort compare; missing parts count as 0 (5.0 == 5.0.0). Null when either is unknown. */
export function compareGameVersions(a: string | null | undefined, b: string | null | undefined): number | null {
  const x = parts(a);
  const y = parts(b);
  if (!x || !y) return null;
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const d = (x[i] ?? 0) - (y[i] ?? 0);
    if (d) return d < 0 ? -1 : 1;
  }
  return 0;
}

/** True when `c` is a non-LIVE channel older than `live`. */
export function olderThanLive(c: VisChannel, live: VisChannel): boolean {
  if (isLive(c)) return false;
  const cmp = compareGameVersions(c.build.game_version, live.build.game_version);
  if (cmp === null) return false;
  if (cmp !== 0) return cmp < 0;
  const a = c.build.change;
  const b = live.build.change;
  return a != null && b != null && a < b;
}

/** True when `c` is a HOTFIX on exactly LIVE's version and build (both known). */
export function sameAsLive(c: VisChannel, live: VisChannel): boolean {
  return isHotfix(c) && compareGameVersions(c.build.game_version, live.build.game_version) === 0 && c.build.change != null && c.build.change === live.build.change;
}

/** The channels hidden while "Show older channels" is off, in list order. */
export function hiddenOlder(channels: readonly VisChannel[]): HiddenChannel[] {
  const live = channels.find(isLive);
  if (!live) return [];
  return channels
    .filter((c) => olderThanLive(c, live) || sameAsLive(c, live))
    .map((c) => ({ channel: c.channel, version: c.build.game_version!.trim(), change: c.build.change, live: live.build.game_version!.trim(), liveChange: live.build.change }));
}

/** The channels to show; the list itself when `showOlder` is on or nothing is older. */
export function visibleChannels<C extends VisChannel>(channels: readonly C[], showOlder: boolean): C[] {
  if (showOlder) return [...channels];
  const hidden = new Set(hiddenOlder(channels).map((h) => h.channel));
  return channels.filter((c) => !hidden.has(c.channel));
}

/** "PTU hidden: older than LIVE (4.9.1 < 4.10.0)"; with equal versions the builds are named; "HOTFIX hidden: same version as LIVE (5.0.205)". */
export function hiddenReason(h: HiddenChannel): string {
  const same = compareGameVersions(h.version, h.live) === 0;
  if (same && h.change === h.liveChange) return `${h.channel} hidden: same version as LIVE (${h.version})`;
  const a = same && h.change != null ? `${h.version} build ${h.change}` : h.version;
  const b = same && h.liveChange != null ? `${h.live} build ${h.liveChange}` : h.live;
  return `${h.channel} hidden: older than LIVE (${a} < ${b})`;
}
