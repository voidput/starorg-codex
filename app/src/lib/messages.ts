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

/** Core warning kinds (`Warning.kind`) as one plain sentence each. Kinds whose detail is
 *  already plain (or carries the only useful fact) are left out and keep their detail. */
const WARNING_TEXT: Record<string, string> = {
  'patch-target-changed': 'A text fix no longer matches the game text, so it was left out.',
  'launcher-running': 'The RSI Launcher is running. Close it before you start the game, or it may put the stock text back.',
  'obtain-hints': 'Some "Where to get" lines were left out: the game data is too old. Read the game data again.',
  cache: 'The game data could not be saved for next time; the next apply reads it again.',
  'owned-ambiguous': 'Some owned blueprint names match more than one blueprint, so they are not marked as owned.',
  'dropped-edit': 'One of your text edits breaks a game text rule and was left out.',
  'override-ignored': 'One of your text edits was left out.',
  'key-collision': 'Two changes wrote the same text; only one was kept.',
  'long-value': 'A text is longer than the game shows.',
  'link-kept': 'The game text file is a link. It was kept, and the game shows its stock text until the next apply.',
  'user-cfg': 'The game language line was changed by hand, so it was left alone.',
  'profile-unknown-key': 'Some saved settings are unknown to this version and were ignored.',
  'ship-names': 'Some ship names could not be used.',
};

/**
 * A core warning in plain words. A patch warning whose detail says the target changed (the core's
 * `TargetChanged` state) gets the same sentence as the mock's `patch-target-changed`. Unknown
 * kinds keep their detail, without a leading `<id>:` code.
 */
export function warningText(w: Warning): string {
  if (w.kind === 'patch' && /target ?changed/i.test(w.detail)) return WARNING_TEXT['patch-target-changed']!;
  if (w.kind === 'patch') return 'A text fix could not be used on this game version, so it was left out.';
  if (w.kind === 'foreign-file') {
    const tool = /from (.+?) \((?:kept|backed)/.exec(w.detail)?.[1]?.trim();
    const its = tool && tool !== 'another tool' ? `${tool}'s` : "Another tool's";
    const done = w.detail.startsWith('removed') ? 'removed' : 'replaced';
    return `${its} text file was ${done}; a copy is kept in Backups.`;
  }
  const known = WARNING_TEXT[w.kind];
  if (known) return known;
  const text = w.detail.replace(/^[a-z0-9]+(?:-[a-z0-9]+)+:\s*/, '').trim();
  return text ? text.charAt(0).toUpperCase() + text.slice(1) : w.detail;
}

/** Why writing to the game is blocked right now, or null. */
export function blockedReason(ch: { channel: string; game_running: boolean; set_up: boolean } | null, busy: boolean): string | null {
  if (!ch) return null;
  if (ch.game_running) return `Game running: close it to apply to ${ch.channel}`;
  if (busy) return 'A job is running';
  return null;
}
