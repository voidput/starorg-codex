/**
 * Message catalogue (spec 9.6): words the player reads for values that come from the core.
 * Components lead with these and keep the technical value (rule slug, reason id, log prefix)
 * in a mono detail line. Imports types only, so `node --test` can load it without a bundler.
 */
import type { OverrideRule, Warning } from './contract/types';

/** M1 `validate::Rule` names in plain words. */
export const RULE_TEXT: Record<OverrideRule, { check: string; label: string; message: string }> = {
  'control-character': { check: 'One line', label: 'Line break or control character', message: 'Write a line break as the two characters \\n; other control characters are not allowed.' },
  'added-em-unbalanced': { check: 'Added tags closed', label: 'Unclosed highlight tag', message: 'Every <EMn> tag you add needs its closing </EMn>.' },
  'em-signature': { check: 'Original tags kept', label: 'Highlight tags changed', message: "Keep the original's <EMn> tags; only the text between them can change." },
  'variable-tokens': { check: 'Game variables kept', label: 'Game variable missing', message: 'Keep every ~variable(...) token of the original; the game fills them in.' },
  'format-specifiers': { check: 'Placeholders kept', label: 'Placeholder missing', message: "Keep the original's %s and %d placeholders, in the same order." },
  'format-key': { check: 'Percent in format text', label: 'Plain % in a format text', message: 'This key is a format string; write a plain % as %%.' },
  'percent-rule': { check: 'Percent signs', label: 'Lone percent sign', message: 'A % must be followed by the end of the text, \\n, or two spaces.' },
  'too-long': { check: 'Length', label: 'Too long', message: 'The text is longer than the game shows.' },
  'raw-loc-key': { check: 'No raw keys', label: 'Raw text key', message: 'Generated text may not show a raw @key the original does not have.' },
  'placeholder-text': { check: 'No placeholders', label: 'Placeholder text', message: 'Generated text may not say PLACEHOLDER where the original does not.' },
};

export function ruleText(rule: string | null | undefined): { check: string; label: string; message: string } {
  return (rule && RULE_TEXT[rule as OverrideRule]) || { check: 'Game text rule', label: 'Breaks a game text rule', message: 'The game could not show this text safely.' };
}

/** Stale reasons (core `apply::stale_reasons`) in plain words. An app update alone is no
 *  reason; `enhancer update` means the new version writes different text. */
const STALE: Record<string, string> = {
  build: 'game update',
  'game data': 'game update',
  profile: 'your settings',
  overrides: 'your edits',
  'enhancer update': 'improved enhancements',
  'where to get': 'WHERE TO GET lines',
  patches: 'patches',
  'ship names': 'ship names',
  'owned blueprints': 'owned blueprints',
  owned: 'owned blueprints',
  blueprints: 'owned blueprints',
  cache: 'game data',
};

export function staleWords(reasons: string[]): string {
  const words = [...new Set(reasons.map((r) => STALE[r] ?? r))];
  return words.join(', ');
}

/** Stale only because the WHERE TO GET lines were left out of the last apply (their game data
 *  was not read yet; core `apply::STALE_OBTAIN`): nothing the player changed. */
export function onlyObtainMissing(reasons: string[]): boolean {
  return reasons.length > 0 && reasons.every((r) => r === 'where to get');
}

/** Why a channel stale only for {@link onlyObtainMissing} wants a re-apply. */
export const OBTAIN_MISSING = 'The WHERE TO GET lines were not ready at the last apply (the game data was still being read).';

/** Log message prefixes from the launch hooks. */
const LOG_PREFIX: [RegExp, string][] = [
  [/^prelaunch:\s*/, 'Before launch: '],
  [/^postexit:\s*/, 'After the game closed: '],
];

/** A log line in plain words, and the raw line when it differs (shown in mono). */
export function logText(message: string): { text: string; raw: string | null } {
  let text = message;
  for (const [re, word] of LOG_PREFIX) text = text.replace(re, word);
  text = text.replace(/:\s*([a-z0-9]+(?:-[a-z0-9]+)+) target changed$/, ': a patch no longer matches the game text');
  return { text, raw: text === message ? null : message };
}

/** Core warning kinds (`Warning.kind`) as one plain sentence each, said the way the core means
 *  it. Kinds whose detail names a key, line or patch get that subject from `warningText`; kinds
 *  left out here keep their detail. */
const WARNING_TEXT: Record<string, string> = {
  'patch-target-changed': 'A text fix no longer matches the game text, so it was left out.',
  'launcher-running': 'The RSI Launcher is running.',
  cache: 'The game data could not be saved for next time; the next apply reads it again.',
  'owned-ambiguous': 'Some owned blueprint names match more than one blueprint, so they are not marked as owned.',
  'link-kept': 'The game text file is a link. It was kept, and the game shows its stock text until the next apply.',
  'user-cfg': 'The game language line was changed by hand, so it was left alone.',
};

const cap = (t: string) => (t ? t.charAt(0).toUpperCase() + t.slice(1) : t);

/** `Sentence (subject)`, or the sentence alone when the core named no subject. */
const withSubject = (sentence: string, subject: string | null | undefined) => (subject ? `${sentence} (${subject})` : sentence);

/** `dropped-edit`: `{key}: {override|generated|added|<category>} [value ]dropped ({rule})`. */
function droppedText(detail: string): string {
  const m = /^(\S+): (.+?) (?:value )?dropped \(([^)]+)\)$/.exec(detail);
  if (!m) return withSubject('A text change breaks a game text rule and was left out.', detail);
  const [, key, layer, rule] = m as unknown as [string, string, string, string];
  if (rule === 'in-stock') return `${key} was not added: the game text already has it.`;
  const why = ruleText(rule).label.toLowerCase();
  if (layer === 'override') return `Your text edit for ${key} was left out: ${why}.`;
  if (layer === 'added') return `The added text ${key} was left out: ${why}.`;
  return `StarOrg's text for ${key} was left out: ${why}.`;
}

/**
 * A core warning in plain words, with the key, patch or line it is about (that subject is the
 * only way to find it). A patch warning whose detail says the target changed (the core's
 * `TargetChanged` state) gets the same sentence as the mock's `patch-target-changed`. Unknown
 * kinds keep their detail as written.
 */
export function warningText(w: Warning): string {
  const d = w.detail;
  switch (w.kind) {
    case 'patch': {
      const id = /^(\S+)/.exec(d)?.[1];
      if (/target ?changed/i.test(d)) return withSubject(WARNING_TEXT['patch-target-changed']!, id && `patch ${id}`);
      return withSubject('A text fix could not be used on this game version, so it was left out.', id && `patch ${id}`);
    }
    case 'patch-target-changed':
    {
      const id = /^(\S+):/.exec(d)?.[1];
      return withSubject(WARNING_TEXT['patch-target-changed']!, id && `patch ${id}`);
    }
    case 'foreign-file': {
      const tool = /from (.+?) \((?:kept|backed)/.exec(d)?.[1]?.trim();
      const its = tool && tool !== 'another tool' ? `${tool}'s` : "Another tool's";
      const done = d.startsWith('removed') ? 'removed' : 'replaced';
      return `${its} text file was ${done}; a copy is kept in Backups.`;
    }
    case 'dropped-edit':
      return droppedText(d);
    case 'key-collision': {
      const m = /^(\S+) folds to the same key on lines (.+?); left out/.exec(d);
      return m ? `The game text has ${m[1]} on more than one line (${m[2]}), so StarOrg does not change it.` : withSubject('The game text has a key on more than one line, so StarOrg does not change it.', d);
    }
    case 'obtain-hints':
      if (d.includes('left for the next run')) return '"Where to get" lines are not ready yet; the next apply adds them.';
      if (d.includes('no description keys')) return '"Where to get" lines were left out: the game data is too old. Read the game data again.';
      return withSubject('Some "Where to get" lines were left out.', d);
    case 'long-value': {
      const m = /^(\S+): (\d+) bytes/.exec(d);
      return m ? `${m[1]} is ${m[2]} bytes long. The game's length limit is not known; check that it shows in full.` : withSubject('A text is long; the game may not show all of it.', d);
    }
    case 'override-ignored':
      return withSubject('One of your text edits was left out.', d);
    case 'profile-unknown-key': {
      const key = /^profile\.toml: (\S+) is not known/.exec(d)?.[1];
      return withSubject('A saved setting is unknown to this version and was ignored.', key ?? d);
    }
    case 'ship-names':
      return withSubject('A ship name could not be used.', d);
  }
  const known = WARNING_TEXT[w.kind];
  if (known) return known;
  return cap(d.trim()) || d;
}

/** Why writing to the game is blocked right now, or null. */
export function blockedReason(ch: { channel: string; game_running: boolean; set_up: boolean } | null, busy: boolean): string | null {
  if (!ch) return null;
  if (ch.game_running) return `Game running: close it to apply to ${ch.channel}`;
  if (busy) return 'A job is running';
  return null;
}
