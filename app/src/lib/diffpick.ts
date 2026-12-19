/**
 * Diff's first A and B (addendum 7.6), as a pure function. A reads as the older side, B as
 * the newer: when the target channel has an older build kept in the dataset cache, A is the
 * newest of those and B the channel's current build ("what changed since the build I read
 * before"); otherwise the first two sources as listed (this build, then the next). Also the
 * A and B option list, published LIVE builds to download included (tests/diffpick.test.ts).
 */
import type { DevSource, DumpRelease } from './contract/dev';

export interface DiffPair {
  a: string | null;
  b: string | null;
}

export function defaultPair(sources: DevSource[] | null | undefined, channel: string): DiffPair {
  const ready = Array.isArray(sources) ? sources.filter((s) => s.state === 'ready') : [];
  const current = ready.find((s) => s.kind === 'build' && s.id === `build:${channel}`);
  // Listed newest first within a channel, right after its build. Only those sharing a dataset
  // with the current build (Diff compares just those; none yet right after a game update,
  // before WHERE TO GET reads the new build). The same game version read again (after an
  // app update) differs in extraction only, so another version comes first.
  const files = new Set((current?.datasets ?? []).map((d) => d.file));
  const cached = ready.filter((s) => s.kind === 'cached' && s.id.startsWith(`cached:${channel}:`) && s.datasets.some((d) => files.has(d.file)));
  const previous = cached.find((s) => !current?.build || s.build !== current.build) ?? cached[0];
  if (current && previous) return { a: previous.id, b: current.id };
  const first = ready[0];
  const a = first?.id ?? null;
  // B: the next one, passing over a cached build that has nothing to compare with A.
  const has = new Set((first?.datasets ?? []).map((d) => d.file));
  const comparable = (s: DevSource) => s.kind !== 'cached' || s.datasets.some((d) => has.has(d.file));
  const b = ready.find((s) => s.id !== a && comparable(s)) ?? ready.find((s) => s.id !== a);
  return { a, b: b?.id ?? null };
}

/**
 * The pair to show once the sources are listed: `cur` (what was picked before, or the last
 * comparison's) as far as its ids are still listed and ready (an older cached build may have
 * been pruned since), the rest filled in as {@link defaultPair} would.
 */
export function keepPair(sources: DevSource[] | null | undefined, channel: string, cur: DiffPair): DiffPair {
  const ready = Array.isArray(sources) ? sources.filter((s) => s.state === 'ready') : [];
  const listed = (id: string | null) => (id !== null && ready.some((s) => s.id === id) ? id : null);
  let a = listed(cur.a);
  let b = listed(cur.b);
  if (a === null) {
    const first = defaultPair(ready, channel);
    a = first.a === b ? (ready.find((s) => s.id !== b)?.id ?? null) : first.a;
    b ??= first.b === a ? null : first.b;
  }
  b ??= ready.find((s) => s.id !== a)?.id ?? null;
  return { a, b };
}

/** A or B option id of a published LIVE build not downloaded yet: picking it downloads it. */
const FETCH = 'fetch:';

export interface PickOption {
  id: string;
  label: string;
}

/**
 * The A and B options: the ready sources, then, only while the Network switch for published
 * LIVE builds is on, the published builds not downloaded yet (a downloaded one is a source
 * already, listed as `dump:<tag>`).
 */
export function pickOptions(sources: DevSource[] | null | undefined, releases: DumpRelease[] | null | undefined, dumpsOn: boolean): PickOption[] {
  const ready = Array.isArray(sources) ? sources.filter((s) => s.state === 'ready') : [];
  const listed = new Set(ready.map((s) => s.id));
  const toFetch = dumpsOn && Array.isArray(releases) ? releases.filter((r) => !r.cached && !listed.has(dumpId(r.tag))) : [];
  return [
    ...ready.map((s) => ({ id: s.id, label: s.label })),
    ...toFetch.map((r) => ({ id: FETCH + r.tag, label: `LIVE ${r.tag} · published, download` })),
  ];
}

/** How many published builds {@link pickOptions} offers for download. */
export function fetchCount(options: PickOption[]): number {
  return options.filter((o) => fetchTag(o.id) !== null).length;
}

/** The tag a download option stands for, or null for a source id. */
export function fetchTag(id: string | null | undefined): string | null {
  if (typeof id !== 'string' || !id.startsWith(FETCH)) return null;
  const tag = id.slice(FETCH.length);
  return tag ? tag : null;
}

/** The source id of a downloaded published build. */
export function dumpId(tag: string): string {
  return `dump:${tag}`;
}

/** The game channel a `build:<CH>` or `cached:<CH>:<build>` source belongs to; null for folders and published builds. */
export function sourceChannel(s: Pick<DevSource, 'id' | 'kind'>): string | null {
  if (s.kind === 'build') return s.id.startsWith('build:') ? s.id.slice('build:'.length) || null : null;
  if (s.kind === 'cached') return s.id.split(':')[1] || null;
  return null;
}

/**
 * The sources Diff offers: a channel's own build and its cached builds are left out while that
 * channel is hidden as older than LIVE (Settings > "Show older channels" off, lib/channelvis.ts).
 */
export function visibleSources<S extends Pick<DevSource, 'id' | 'kind'>>(sources: readonly S[], hidden: Iterable<string>): S[] {
  const h = new Set(hidden);
  if (!h.size) return [...sources];
  return sources.filter((s) => {
    const ch = sourceChannel(s);
    return ch === null || !h.has(ch);
  });
}
