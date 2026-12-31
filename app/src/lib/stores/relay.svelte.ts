/**
 * Telemetry relay (experimental) state, shared by Settings → Advanced → Experimental → Share with a relay,
 * the join dialog (mounted once in App.svelte) and the Live telemetry status strip.
 *
 * The status comes from `relay_status` and every command's answer; the `relay` event updates
 * the connection and the frame count in between. While the Settings card is open it reads the
 * status again once a second ([`watch`]), so the "Next frame" preview changes at most once a
 * second. Nothing here ever holds the client token: the backend never hands it out.
 *
 * A poll answer asked before a change is dropped ([`StatusGate`]): `save` builds the whole
 * `[relay]` table from the last status, so an old answer must never replace a newer one.
 *
 * Join links: [`openJoinLink`] takes the text of a pasted `starorg-codex://relay/join` link;
 * [`startJoinLinks`] (App.svelte, once) takes the one the OS handed to the app, waiting at
 * start or announced by `relay-link`. Both open the confirm dialog. Only "Use this relay" in that
 * dialog calls `relay_accept_join`, which fills in the address and room and turns nothing on
 * (it turns sharing off when the link names another relay or room).
 */
import { api, getTransport, toContractError } from '@/lib/contract/client';
import { relaySlotApi, relayApi, type RelayAddressNeed, type RelayAnswer, type RelayGroups, type RelayLinkCheck, type RelaySettings, type RelayStatus } from '@/lib/contract/relay';
import { JoinQueue, StatusGate, askToastKey, askView, cleanLink, relayAvailable, relayOn, setupBlock, signOutFailure, watchJoinLinks } from '@/lib/relay';
import { RELAY_PLUGIN } from '@/lib/plugins';
import type { RelayPart } from '@/lib/relayplugin';
import { LINK_KEPT_MS, linkNeeds, needsAddressConfirm, partOfStep, relaySlotBuild } from '@/lib/relayslot';
import type { WizardStep } from '@/lib/relaywizard';
import { app } from './app.svelte';
import { plugins } from './plugins.svelte';
import { telemetry } from './telemetry.svelte';
import { dismiss, toast } from './toast.svelte';

/** How often the open Settings card reads the status (and so the preview) again. */
export const RELAY_POLL_MS = 1000;

class RelayState {
  status = $state.raw<RelayStatus | null>(null);
  busy = $state(false);
  /** A browser sign-in started from this window is waiting. */
  signingIn = $state(false);
  /** The confirm dialog's link and its check; null while closed. */
  join = $state.raw<{ link: string; check: RelayLinkCheck } | null>(null);
  /** A link that arrives while the dialog is open waits for its answer. */
  private joins = new JoinQueue<{ link: string; check: RelayLinkCheck }>((j) => (this.join = j));

  enabled = $derived(!!this.status?.settings.enabled);
  /**
   * Sharing with a relay is part of this build (`relayAvailable`). False until the status says so:
   * every relay control, sentence, search entry, the wizard and the join dialog stay hidden.
   */
  available = $derived(relayAvailable(this.status));
  /** Its plugin is on too: only then does any relay part show (the join dialog aside). */
  on = $derived(relayOn(this.status));

  private unlisten: Promise<() => void> | null = null;
  private unplug: Promise<() => void> | null = null;
  private gate = new StatusGate();
  private watchers = 0;
  private timer: ReturnType<typeof setInterval> | null = null;

  private listen(): void {
    // The plugin's switch in the Plugins list, also when another window turned it.
    this.unplug ??= getTransport().then((t) =>
      t.onPlugins((l) => {
        const row = l.plugins.find((p) => p.id === RELAY_PLUGIN);
        if (row && this.status && row.enabled !== this.status.plugin) void this.load(true);
      }),
    );
    this.unlisten ??= api.onRelay((e) => {
      if (this.status) this.status = { ...this.status, publisher: e.publisher, frames_sent: e.frames_sent };
    });
  }

  private take(s: RelayStatus): RelayStatus {
    this.status = s;
    this.noticeAsk(s);
    if (!relayOn(s)) {
      this.panelOpen = false;
      this.wizardOpen = false;
      this.starting = false;
    }
    return s;
  }

  /** A change: answers of polls asked before or during it are dropped. */
  private async change(f: () => Promise<RelayStatus>): Promise<RelayStatus> {
    this.gate.begin();
    try {
      return this.take(await f());
    } finally {
      this.gate.end();
    }
  }

  async load(quiet = false): Promise<RelayStatus | null> {
    this.listen();
    const ticket = this.gate.ticket();
    try {
      const s = await relayApi.status();
      // Asked before a change finished: the change's own answer is newer.
      if (!this.gate.fresh(ticket)) return this.status ?? s;
      return this.take(s);
    } catch (e) {
      if (!quiet) toast('error', 'Could not read the relay state', toContractError(e).message);
      return null;
    }
  }

  /** Read the status once a second while a view needs the preview; returns the stop function. */
  watch(): () => void {
    this.watchers++;
    if (!this.timer) this.timer = setInterval(() => void this.load(true), RELAY_POLL_MS);
    void this.load();
    return () => {
      this.watchers--;
      if (this.watchers <= 0 && this.timer) {
        clearInterval(this.timer);
        this.timer = null;
        this.watchers = 0;
      }
    };
  }

  // ---- The relay as a plugin the user installs (lib/relayslot.ts) ----------------------------------

  /** The relay is a plugin the user installs in this build: the backend's fact, read from its row. */
  get slotBuild(): boolean {
    return relaySlotBuild(plugins.list);
  }

  /** The relay is on the user's own network or this PC and they have not allowed it yet (RelayAddressDialog.svelte). */
  addressAsk = $state.raw<RelayAddressNeed | null>(null);
  private addressDone: ((ok: boolean) => void) | null = null;

  /**
   * Before anything that connects: a relay on the user's own network or on this PC needs one extra
   * yes. The name is looked up only now, by the user's own press. Throws with the reason; false: no.
   */
  private async addressAllowed(): Promise<boolean> {
    if (!this.slotBuild) return true;
    const need = await relaySlotApi.checkAddress();
    if (!needsAddressConfirm(need)) return true;
    this.addressDone?.(false);
    return new Promise((done) => {
      this.addressDone = done;
      this.addressAsk = need;
    });
  }

  /** The answer to that question. Throws with the reason: the dialog stays and shows it. */
  async answerAddress(yes: boolean): Promise<void> {
    const need = this.addressAsk;
    if (yes && need) await this.change(() => relaySlotApi.confirmAddress(need));
    this.addressAsk = null;
    const done = this.addressDone;
    this.addressDone = null;
    done?.(yes);
  }

  /** The part of the page to open and focus; `n` goes up with every request (RelayPanel.svelte). */
  reveal = $state.raw<{ part: RelayPart | null; n: number }>({ part: null, n: 0 });
  /** The last request that was shown: a page opened later does not open that part again. */
  revealed = 0;
  /** Relay panels on screen now. */
  panels = 0;

  /** Show the relay's page at a part (null: the first that is missing), where one is open or on Live telemetry. */
  openPage(part: RelayPart | null): void {
    this.reveal = { part, n: this.reveal.n + 1 };
    if (this.panels > 0) return;
    if (telemetry.enabled && this.on) {
      this.panelOpen = true;
      app.go('telemetry');
    } else app.go('share-relay');
  }

  /** A join link that waits for the plugin to be installed. */
  private kept: { link: string; at: number } | null = null;

  keepLink(link: string): void {
    this.kept = { link, at: Date.now() };
  }

  /** After an install: the link that waited for it opens its dialog again. */
  async linkAgain(): Promise<void> {
    const k = this.kept;
    if (!k || Date.now() - k.at > LINK_KEPT_MS) {
      this.kept = null;
      return;
    }
    const check = await relayApi.parseLink(k.link).catch(() => null);
    if (!check || linkNeeds(check.refused?.reason)) return;
    this.kept = null;
    // The backend's own copy is this link: it must not open a second dialog.
    void relayApi.dismissLink().catch(() => undefined);
    this.joins.offer({ link: k.link, check });
  }

  /** Saves run one after another, each on top of the one before (a field left by Tab saves while the next one is typed). */
  private saving: Promise<unknown> = Promise.resolve();

  /**
   * Save `[relay]`: only the keys in `patch` change (a group switch names only its own group).
   * Throws so the caller can show the backend's reason inline.
   */
  save(patch: Partial<Omit<RelaySettings, 'groups'>> & { groups?: Partial<RelayGroups> }, password: string | null = null): Promise<RelayStatus> {
    const run = async () => {
      const cur = this.status ?? (await this.load());
      if (!cur) throw new Error('The relay state could not be read.');
      const settings: RelaySettings = { ...cur.settings, ...patch, groups: { ...cur.settings.groups, ...(patch.groups ?? {}) } };
      this.busy = true;
      try {
        return await this.change(() => relayApi.setSettings({ settings, password }));
      } finally {
        this.busy = false;
      }
    };
    const p = this.saving.then(run, run);
    this.saving = p.catch(() => undefined);
    return p;
  }

  /** The relay's Discord sign-in in the system browser. Resolves false when cancelled or failed. */
  async signIn(): Promise<boolean> {
    if (this.signingIn) return false;
    try {
      if (!(await this.addressAllowed())) return false;
    } catch (e) {
      toast('error', 'Not signed in', toContractError(e).message);
      return false;
    }
    if (this.signingIn) return false;
    this.signingIn = true;
    // The backend reports `in_progress` too; read it so the Cancel shows at once.
    setTimeout(() => void this.load(true), 300);
    try {
      // Not a change for the gate: the polls meanwhile show the waiting sign-in (Cancel).
      this.take(await relayApi.signIn());
      return true;
    } catch (e) {
      const c = toContractError(e);
      if (c.code !== 'cancelled') toast('error', 'Not signed in', c.message);
      void this.load(true);
      return false;
    } finally {
      this.signingIn = false;
    }
  }

  async cancelSignIn(): Promise<void> {
    try {
      this.take(await relayApi.cancelSignIn());
    } catch (e) {
      toast('error', 'Could not cancel the sign-in', toContractError(e).message);
    }
  }

  /** The fallback: a client token copied from the relay's page. Throws with the reason. */
  async pasteToken(token: string): Promise<boolean> {
    if (!(await this.addressAllowed())) return false;
    this.busy = true;
    try {
      await this.change(() => relayApi.pasteToken(token));
      return true;
    } finally {
      this.busy = false;
    }
  }

  async signOut(): Promise<void> {
    this.busy = true;
    try {
      await this.change(() => relayApi.signOut());
      toast('success', 'Signed out of the relay', 'The sign-in was removed from this computer.');
    } catch (e) {
      // Signed out already in every case but "not available": the card shows it at once.
      const f = signOutFailure(toContractError(e));
      toast(f.tone, f.title, f.detail);
      void this.load(true);
    } finally {
      this.busy = false;
    }
  }

  async retry(): Promise<void> {
    try {
      if (!(await this.addressAllowed())) return;
      this.take(await relayApi.retry());
    } catch (e) {
      toast('error', 'Could not retry', toContractError(e).message);
    }
  }

  /**
   * Open the join confirm dialog for a link's text (pasted, or from the link handler). Changes
   * nothing: a refused link shows its reason in the dialog.
   */
  async openJoinLink(text: string): Promise<void> {
    if (!this.available) return;
    const link = cleanLink(text);
    if (!link) return;
    try {
      const check = await relayApi.parseLink(link);
      if (!this.status) void this.load(true);
      this.joins.offer({ link, check });
    } catch (e) {
      toast('error', 'Could not read the link', toContractError(e).message);
    }
  }

  /**
   * Open the confirm dialog for every join link the OS hands to the app: the one waiting at
   * start (its event fired before this page loaded) and each later one. Call once (App.svelte);
   * returns the stop function. Showing the dialog changes nothing.
   */
  startJoinLinks(): () => void {
    // A build without the relay never watches (its backend holds no link either).
    let stop: (() => void) | null = null;
    let stopped = false;
    void this.load(true).then((s) => {
      if (stopped || !relayAvailable(s)) return;
      stop = watchJoinLinks(
        { pendingLink: () => relayApi.pendingLink(), onRelayLink: (cb) => api.onRelayLink(cb) },
        (p) => {
          if (!this.available) return;
          this.joins.offer({ link: p.link, check: p.check });
        },
        (e) => toast('error', 'Could not read the join link', toContractError(e).message),
      );
    });
    return () => {
      stopped = true;
      stop?.();
    };
  }

  closeJoin(): void {
    // One that only waited for the plugin, and was not kept: the backend's copy goes too.
    if (linkNeeds(this.join?.check.refused?.reason) && !this.kept) void relayApi.dismissLink().catch(() => undefined);
    this.joins.done();
  }

  /** The "Set up relay sharing" wizard (RelayWizard.svelte, mounted once in App.svelte). */
  wizardOpen = $state(false);
  /** The Relay settings drawer on the Live telemetry page (RelayDrawer.svelte; the relay's settings live there). */
  panelOpen = $state(false);

  /** Where the wizard opens: a step, or the first one still missing. */
  wizardAt = $state<WizardStep | 'missing'>('relay');

  openWizard(at: WizardStep | 'missing' = 'relay'): void {
    if (this.status && !this.on) return;
    // The plugin has no wizard: its page opens at the part instead.
    if (this.slotBuild) return this.openPage(partOfStep(at));
    if (!this.status) void this.load(true);
    this.wizardAt = at;
    this.wizardOpen = true;
  }

  /** The question before sharing starts is open (RelayStartDialog.svelte). */
  starting = $state(false);
  private startedFrom: HTMLElement | null = null;

  /** Start sharing: what is missing opens the setup there, else the question. */
  async askStart(): Promise<void> {
    this.startedFrom = document.activeElement?.closest<HTMLElement>('[data-relay-controls]') ?? null;
    const s = await this.load(true);
    if (!relayOn(s)) return;
    if (setupBlock(s!.blocked_by)) this.openWizard('missing');
    else this.starting = true;
  }

  /** After the question: the first control where it was asked (its Start may be gone). */
  focusBack(): void {
    this.startedFrom?.querySelector<HTMLElement>('button:not([disabled])')?.focus();
  }

  /** Start (after the question) and Stop. */
  async setSharing(on: boolean): Promise<void> {
    try {
      if (on && !(await this.addressAllowed())) return;
      const s = await this.save({ enabled: on });
      if (s.settings.enabled) toast('success', 'Relay sharing on', 'Data is sent only while the game streams, with the kinds you chose.');
      else toast('success', 'Relay sharing off', 'Nothing is sent. You stay signed in to the relay.');
    } catch (e) {
      toast('error', on ? 'Could not start sharing' : 'Could not stop sharing', toContractError(e).message);
    }
  }

  /** The See my team switch. Throws with the reason. */
  async setTeam(on: boolean): Promise<void> {
    if (on && !(await this.addressAllowed())) return;
    await this.save({ team: on });
  }

  /** The reconnect question and the game-closed clock are being followed (App.svelte, once). */
  private asking: { onLive: () => boolean; toastKey: string | null; toastId: number | null; off: Promise<() => void> } | null = null;

  /**
   * Follow the reconnect question and the game-closed clock: read the status again on each
   * `relay-ask` event, and away from the Live telemetry page show the question as a toast (it
   * stays until answered or closed; it never takes the focus). Call once; returns the stop function.
   */
  startAsk(onLive: () => boolean): () => void {
    const off = api.onRelayAsk(() => void this.load(true));
    this.asking = { onLive, toastKey: null, toastId: null, off };
    void this.load(true);
    return () => {
      void off.then((f) => f());
      this.asking = null;
    };
  }

  /** A new question (or a new answer to the check) away from the Live page: one toast for it. */
  private noticeAsk(s: RelayStatus): void {
    const a = this.asking;
    if (!a) return;
    const key = relayOn(s) ? askToastKey(s.ask) : null;
    if (key === a.toastKey) return;
    if (a.toastId !== null) dismiss(a.toastId);
    a.toastKey = key;
    a.toastId = null;
    const v = askView(s.ask);
    if (!key || !v || a.onLive()) return;
    const main = v.primary;
    const action = main === 'reconnect' || main === 'try_again' ? { label: v.labels[main], run: () => void this.answer(main) } : undefined;
    a.toastId = toast(v.tone === 'warning' ? 'warning' : 'info', v.title, `${v.detail} Answer it on the Live telemetry page.`, action, null);
  }

  /** Reconnect, Not now, Dismiss, Try again, or Stay connected. */
  async answer(answer: RelayAnswer): Promise<void> {
    try {
      if ((answer === 'reconnect' || answer === 'try_again') && !(await this.addressAllowed())) return;
      const s = await this.change(() => relayApi.answer(answer));
      if (answer === 'reconnect') toast('success', 'Reconnecting', s.settings.enabled ? 'Data is sent only while the game streams, with the kinds you chose.' : 'See my team connects while the game streams.');
    } catch (e) {
      toast('error', answer === 'reconnect' ? 'Could not reconnect' : 'Could not save the answer', toContractError(e).message);
      void this.load(true);
    }
  }

  /** Another join link waits for its own dialog. */
  get joinWaiting(): boolean {
    return this.joins.waiting;
  }

  /** "Not now" to "Start it again?": any save ends the question. */
  async dismissWasOn(): Promise<void> {
    try {
      await this.save({});
    } catch (e) {
      toast('error', 'Could not save the relay settings', toContractError(e).message);
    }
  }

  closeWizard(): void {
    this.wizardOpen = false;
  }

  /** The wizard's link check: `relay_parse_link` only, so nothing changes. Throws with the reason. */
  async checkLink(text: string): Promise<{ link: string; check: RelayLinkCheck } | null> {
    const link = cleanLink(text);
    if (!link) return null;
    return { link, check: await relayApi.parseLink(link) };
  }

  /** "Use this relay" in the wizard, after it showed the link's host: fills in the address, room and invite only. Throws with the reason. */
  async acceptLink(link: string): Promise<RelayStatus> {
    this.busy = true;
    try {
      return await this.change(() => relayApi.acceptJoin(link));
    } finally {
      this.busy = false;
    }
  }

  /** "Use this relay" in the dialog: fills in the address and room only. Throws with the reason. */
  async acceptJoin(): Promise<RelayStatus> {
    const j = this.join;
    if (!j?.check.join) throw new Error('This link cannot be used.');
    const s = await this.change(() => relayApi.acceptJoin(j.link));
    this.joins.done();
    return s;
  }
}

export const relay = new RelayState();
