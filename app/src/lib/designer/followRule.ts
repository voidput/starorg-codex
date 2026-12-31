/**
 * When a round that arrives takes the place of the one on the screen
 * (docs/plans/specs/mcp-cockpit-designs.md, "A round that arrives while the player clicks").
 * The player saves only what they saw: Rust checks the round (`Drafts::finish`) and is the promise;
 * this keeps the drawing from changing under a pointer, a dialog or a half-written comment.
 *
 * - `shown`: what is drawn; `newest`: the last readable round that arrived.
 * - A swap comes only while following, with nothing that holds it (`hold`), `RELEASE_MS` after the
 *   last hold ended and `SWAP_GAP_MS` after the swap before. Rounds in between are skipped.
 * - For `SETTLE_MS` after a swap is painted nothing acts: a finger may have been on its way.
 * - A press remembers what was shown when it began (`press`); it acts only on that (`mayAct`).
 *
 * Pure, with the clock given; node tests (tests/followrule.test.ts). The component asks `due` when
 * to look again.
 */
export const RELEASE_MS = 400;
export const SETTLE_MS = 800;
export const SWAP_GAP_MS = 1000;
/** A click comes at most this long after its pointer or key went up. */
const CLICK_MS = 600;

export type Refusal = 'settling' | 'changed' | 'newer';

export class FollowRule<T> {
  shown: T;
  newest: T;
  following = true;
  readonly #now: () => number;
  readonly #holds = new Set<string>();
  #freeAt = -Infinity;
  #swapAt = -Infinity;
  #settleFrom = -Infinity;
  #press: { on: T; bad: number | null; upAt: number | null } | null = null;
  /** The current round's number when it cannot be read, as the window says it. */
  #bad: number | null = null;
  #badAt = -Infinity;

  constructor(first: T, now: () => number = () => performance.now()) {
    this.shown = first;
    this.newest = first;
    this.#now = now;
  }

  get held(): boolean {
    return this.#holds.size > 0;
  }

  hold(name: string, on: boolean): void {
    if (on) this.#holds.add(name);
    else if (this.#holds.delete(name) && !this.#holds.size) this.#freeAt = this.#now();
  }

  arrive(v: T): void {
    this.newest = v;
  }

  /** The window says that this round is the current one and cannot be read; null: it can. */
  unreadable(round: number | null): void {
    if (round === this.#bad) return;
    this.#bad = round;
    this.#badAt = this.#now();
  }

  /** Milliseconds until the newest may come in; null: not before something else happens. */
  due(): number | null {
    if (this.newest === this.shown || !this.following || this.held) return null;
    return Math.max(0, this.#freeAt + RELEASE_MS - this.#now(), this.#swapAt + SWAP_GAP_MS - this.#now());
  }

  /** The newest comes in when it is due. */
  step(): boolean {
    if (this.due() !== 0) return false;
    this.showNow();
    return true;
  }

  /** The player asked for it, or made it: nothing holds that back. */
  showNow(): void {
    if (this.shown === this.newest) return;
    this.shown = this.newest;
    this.#swapAt = this.#settleFrom = this.#now();
  }

  /** The swap is on the screen now: the settling counts from here. */
  painted(): void {
    this.#settleFrom = this.#now();
  }

  /** Milliseconds for which nothing acts yet. */
  settling(): number {
    return Math.max(0, this.#settleFrom + SETTLE_MS - this.#now());
  }

  /** A pointer or a key goes down. */
  press(): void {
    this.#press = { on: this.shown, bad: this.#bad, upAt: null };
  }
  release(): void {
    if (this.#press) this.#press.upAt = this.#now();
  }

  /** Why a click in the drawing does not count now; null: it does. It names the round it was made on. */
  mayPick(): Refusal | null {
    if (this.settling() > 0) return 'settling';
    const p = this.#pressed();
    return p && p.on !== this.shown ? 'changed' : null;
  }

  /** The same for Save, Replace, Discard and going back. */
  mayAct(): Refusal | null {
    return this.mayPick() ?? (this.newest === this.shown ? null : 'newer');
  }

  /**
   * Going back takes the place of the current round, so that has to be one the player had on the
   * screen; or one that cannot be read, out of which it is the way, once the window has said so.
   */
  mayGoBack(): Refusal | null {
    const no = this.mayAct();
    if (no || this.#bad === null) return no;
    const p = this.#pressed();
    return (p && p.bad !== this.#bad) || this.#now() - this.#badAt < SETTLE_MS ? 'changed' : null;
  }

  /** The press a click now belongs to. */
  #pressed() {
    const p = this.#press;
    return p && (p.upAt === null || this.#now() - p.upAt < CLICK_MS) ? p : null;
  }
}
