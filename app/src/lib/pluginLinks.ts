/**
 * Links for sandboxed plugins (docs/plans/specs/plugin-sandbox.md, section 22.16): the example
 * link of a declaration, what a link takes in words, the watcher that hands every arrival to the
 * store, the one question with its answer, and the moment in which it takes no yes. The backend checks links; nothing here does.
 */
import type { PluginLink, PluginLinkAnswer, PluginLinkAnswered, PluginLinkAsk, PluginLinkOff, PluginLinkParam, PluginLinkPending } from '@/lib/contract/pluginlinks';

/** As src-tauri/src/pluginlink.rs reads a number. */
const NUMBER = /^-?(0|[1-9]\d{0,15})(\.\d{1,6})?$/;

function exampleValue({ kind }: PluginLinkParam): string {
  switch (kind.t) {
    case 'text':
      return 'example'.slice(0, kind.max_length);
    case 'number':
      return [1, 0, Math.ceil(kind.min), kind.min, kind.max].filter((n) => n >= kind.min && n <= kind.max).map((n) => String(n + 0)).find((s) => NUMBER.test(s)) ?? String(kind.min);
    case 'bool':
      return 'true';
    case 'choice':
      return kind.choices[0] ?? '';
  }
}

/** A link that works, with every value filled in. `ownId`: the id inside the package. */
export function exampleLink(ownId: string, link: PluginLink): string {
  const query = link.params.map((p) => `${p.name}=${encodeURIComponent(exampleValue(p))}`).join('&');
  return `starorg-codex://plugin/${ownId}/${link.name}${query && `?${query}`}`;
}

/** "text, at most 20 characters", ... */
export function paramText(p: PluginLinkParam): string {
  const k = p.kind;
  const what = k.t === 'text' ? `text, at most ${k.max_length} characters` : k.t === 'number' ? `a number from ${k.min} to ${k.max}` : k.t === 'bool' ? 'true or false' : `one of ${k.choices.join(', ')}`;
  return p.required ? what : `${what}; may be left out`;
}

/** "2 links, 1 button". */
export function linksSummary(links: number, opens: number): string {
  const n = (count: number, one: string) => (count ? [`${count} ${one}${count === 1 ? '' : 's'}`] : []);
  return [...n(links, 'link'), ...n(opens, 'button')].join(', ');
}

/** "1 value", "5 values". */
export const valueCount = (n: number): string => `${n} value${n === 1 ? '' : 's'}`;

export type PluginLinkQuestion = PluginLinkAsk | PluginLinkOff;

export interface PluginLinkAsked {
  question: PluginLinkQuestion | null;
  /** Its yes is being carried out. */
  busy: boolean;
  /** Why its last yes did not work. */
  error: string | null;
}

const NOTHING: PluginLinkAsked = { question: null, busy: false, error: null };

/**
 * The question on the screen and its answer, by ticket: an answered question does not come back
 * with a late look at the backend, and what became of an answer touches only the question it was for.
 * `send` answers in the backend and throws why it did not work, in words. `set` shows the state.
 */
export function linkQuestion(send: (ticket: number, answer: PluginLinkAnswer) => Promise<PluginLinkAnswered>, set: (s: PluginLinkAsked) => void) {
  let s = NOTHING;
  /** Answered, or being answered. */
  const answered = new Set<number>();
  const put = (next: PluginLinkAsked) => set((s = next));
  return {
    take(q: PluginLinkQuestion): void {
      if (!answered.has(q.ticket) && s.question?.ticket !== q.ticket) put({ ...NOTHING, question: q });
    },
    /** What the backend said to a yes; null: nothing was done, or it was a no. */
    async answer(ticket: number, answer: PluginLinkAnswer): Promise<PluginLinkAnswered | null> {
      const q = s.question;
      if (!q || q.ticket !== ticket || s.busy) return null;
      answered.add(ticket);
      if (answer === 'cancel') {
        put(NOTHING);
        // Over anyway: at the latest after 10 minutes.
        await send(ticket, answer).catch(() => {});
        return null;
      }
      put({ question: q, busy: true, error: null });
      const shown = () => s.question?.ticket === ticket;
      try {
        const done = await send(ticket, answer);
        if (shown()) put(NOTHING);
        return done;
      } catch (e) {
        if (shown()) {
          answered.delete(ticket);
          put({ question: q, busy: false, error: e instanceof Error ? e.message : String(e) });
        }
        return null;
      }
    },
  };
}

/**
 * Calls `set(true)` once the window was in front for `ms` without a press, for a button that must
 * not take a press meant for something else. Coming to the front starts the time again, and so does
 * every press before it is over. Returns the stop function.
 */
export function readyAfter(ms: number, set: (ready: boolean) => void, win: EventTarget = window, doc: EventTarget = document): () => void {
  let ready = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const start = () => {
    clearTimeout(timer);
    set((ready = false));
    timer = setTimeout(() => set((ready = true)), ms);
  };
  const press = () => {
    if (!ready) start();
  };
  const all: [EventTarget, string, () => void, boolean][] = [
    [win, 'focus', start, false],
    [doc, 'visibilitychange', start, false],
    [win, 'pointerdown', press, true],
    [win, 'keydown', press, true],
  ];
  for (const [on, name, f, capture] of all) on.addEventListener(name, f, capture);
  start();
  return () => {
    clearTimeout(timer);
    for (const [on, name, f, capture] of all) on.removeEventListener(name, f, capture);
  };
}

/** Where links come from (`pluginLinksApi.pending`, `api.onPluginLink`). */
export interface PluginLinkSource {
  pending(): Promise<PluginLinkPending | null>;
  onPluginLink(cb: () => void): Promise<() => void>;
}

/** Hands on what waits already (a cold start, a reload) and each later arrival. Returns the stop function. */
export function watchPluginLinks(src: PluginLinkSource, take: (l: PluginLinkPending) => void): () => void {
  let stopped = false;
  const fetch = async () => {
    const l = await src.pending().catch(() => null);
    if (l && !stopped) take(l);
  };
  const unlisten = src.onPluginLink(() => void fetch());
  // Listen first, then look: a link arriving in between is fetched by one of the two.
  void unlisten.then(fetch, fetch);
  return () => {
    stopped = true;
    void unlisten.then((u) => u()).catch(() => {});
  };
}
