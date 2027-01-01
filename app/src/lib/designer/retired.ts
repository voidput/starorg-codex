/**
 * Parts that left the app. A design that still has one opens, saves and imports as before, without
 * it: an element of these kinds is not read (panel.ts), nor is a place that holds one of these
 * built-in panels (designs.ts, overlayDesigns.ts). Nothing is said of it, and an empty page is a
 * page. Rust drops the same kinds. Node tests (tests/retired.test.ts).
 */
export const RETIRED_KINDS: readonly string[] = ['party', 'squad', 'fleet', 'target', 'help'];
export const RETIRED_PANELS: readonly string[] = ['builtin-party', 'builtin-party-compact', 'builtin-party-strip', 'builtin-my-squad', 'builtin-fleet', 'builtin-called-target', 'builtin-need-help'];

export const isRetiredKind = (v: unknown): boolean => RETIRED_KINDS.includes(v as string);
export const isRetiredPanel = (v: unknown): boolean => RETIRED_PANELS.includes(v as string);
