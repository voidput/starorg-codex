/**
 * The teammates of one window (docs/plans/specs/relay-party-fleet.md 12): `relay_team` read while a
 * team part is mounted ([`hold`], a refcount), again at each `relay-team` event (it carries
 * nothing, so nothing can be picked up on the way). One clock tick a second lets the times run on.
 *
 * In memory only: the last hold let go empties it, and an answer that comes after that is dropped.
 * A paired device never asks (lib/remote/transport.ts serves none); a build without the relay
 * answers "not implemented" and the parts say so.
 */
import { api, getTransport, toContractError } from '@/lib/contract/client';
import { relayApi } from '@/lib/contract/relay';
import { NO_TEAM, type HelpHost, type SeeTeam, type TeamFeed } from '@/lib/designer/team';

class TeamState implements HelpHost {
  feed = $state.raw<TeamFeed>(NO_TEAM);
  now = $state(Date.now());
  /** See my team's switch: only the app window may read it, and sets it (App.svelte). */
  see = $state<SeeTeam | undefined>(undefined);
  /** What a part is given: the teammates and the switch. */
  readonly shown = $derived<TeamFeed>(this.see ? { ...this.feed, see: this.see } : this.feed);

  #holds = 0;
  /** One more at every start and stop: an answer or a listener of an older run does nothing. */
  #run = 0;
  #reading = false;
  #again = false;
  #off: (() => void) | null = null;
  #tick: ReturnType<typeof setInterval> | null = null;

  hold(): () => void {
    if (this.#holds++ === 0) this.#start();
    let held = true;
    return () => {
      if (!held) return;
      held = false;
      if (--this.#holds === 0) this.#stop();
    };
  }

  #start(): void {
    const run = ++this.#run;
    this.now = Date.now();
    this.#tick = setInterval(() => (this.now = Date.now()), 1000);
    void (async () => {
      const t = await getTransport();
      if (run !== this.#run) return;
      if (t.kind === 'remote') {
        this.feed = { state: 'device', team: null, at: Date.now() };
        return;
      }
      const off = await api.onRelayTeam(() => void this.#read(run));
      if (run !== this.#run) return off();
      this.#off = off;
      await this.#read(run);
    })().catch(() => {});
  }

  #stop(): void {
    this.#run++;
    this.#off?.();
    this.#off = null;
    if (this.#tick) clearInterval(this.#tick);
    this.#tick = null;
    this.#reading = this.#again = false;
    this.feed = NO_TEAM;
  }

  /** One read at a time; a change meanwhile reads once more. */
  async #read(run: number): Promise<void> {
    if (run !== this.#run) return;
    if (this.#reading) {
      this.#again = true;
      return;
    }
    this.#reading = true;
    let next: TeamFeed;
    try {
      next = { state: 'ok', team: await relayApi.team(), at: Date.now() };
    } catch (e) {
      // What cannot be read now is not shown as if it were now.
      next = { state: toContractError(e).code === 'not-implemented' ? 'absent' : 'ok', team: null, at: Date.now() };
    }
    if (run !== this.#run) return;
    this.#reading = false;
    this.now = Date.now();
    this.feed = next;
    if (this.#again) {
      this.#again = false;
      await this.#read(run);
    }
  }

  async call(on: boolean): Promise<string | null> {
    const run = this.#run;
    try {
      const team = await relayApi.needHelp(on);
      if (run === this.#run) {
        this.now = Date.now();
        this.feed = { state: 'ok', team, at: this.now };
      }
      return null;
    } catch (e) {
      return toContractError(e).message;
    }
  }
}

export const team = new TeamState();
