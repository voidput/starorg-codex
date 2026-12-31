<script lang="ts">
  /**
   * Everything of the telemetry relay in one self-contained component (docs/user-guide.md "Share
   * with a relay", docs/plans/specs/telemetry-relay.md): the page under Sharing, the drawer of
   * the Live telemetry page and any other place show this one. It brings no card and no padding
   * of its own. With the plugin off it is one line and a link to the switch (PluginOff).
   *
   * Sharing comes first and is always open: the connection or why nothing is sent, and Start
   * sharing (greyed out until nothing is missing; it asks first) or Stop sharing. Below it three
   * collapsed parts (PluginSection), each a line while closed: Relay and room, Sign-in, What is
   * sent. Only the first one that still needs something is open; filling it in opens the next.
   *
   * Sign-in is the relay's Discord flow in the system browser, with a pasted client token as the
   * fallback (cleared from the field after use). This side only sees the name and expiry. The
   * status is read again once a second while this is open ([`relay.watch`]), so the preview is
   * never older than a second.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import LogIn from '@lucide/svelte/icons/log-in';
  import Link from '@lucide/svelte/icons/link';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import Wand from '@lucide/svelte/icons/wand-sparkles';
  import { tick, untrack } from 'svelte';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import SwitchRow, { SWITCH_INDENT_SM } from '@/components/common/SwitchRow.svelte';
  import PluginOff from '@/components/common/PluginOff.svelte';
  import PluginSection from '@/components/settings/plugins/PluginSection.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { toContractError } from '@/lib/contract/client';
  import type { RelayGroup } from '@/lib/contract/relay';
  import SelectField from '@/components/common/SelectField.svelte';
  import RelayAskNotice from '@/components/telemetry/RelayAskNotice.svelte';
  import { BLOCK_TEXT, LEAVE_HINT, ON_START_HINT, ON_START_OPTIONS, RELAY_SECTION, RELAY_WARNING, TEAM_LIFE_NOTE, TEAM_NOTE, WAS_ON_OFF, expiryText, fieldParts, groupRows, keyringChecking, leaveOptions, leaveView, needsText, previewBlocks, setupBlock, signInNeeded, statusSentence, teamStatus, wasOnText } from '@/lib/relay';
  import { entryLabel } from '@/lib/relaywizard';
  import { RELAY_PLUGIN, pluginAnchor, sentence } from '@/lib/plugins';
  import { heldChip, packageReady } from '@/lib/pluginPackages';
  import { RELAY_NOT_INSTALLED } from '@/lib/relayslot';
  import { revealSetting } from '@/lib/settingsNav.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { relay } from '@/lib/stores/relay.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { firstNeeded, partSummary, type RelayPart } from '@/lib/relayplugin';
  import { cn } from '@/lib/utils';

  /** `notice`: show the reconnect question and the game-closed clock here too (not in the Live page's drawer: the page shows them). */
  let { notice = true }: { notice?: boolean } = $props();

  $effect(() => untrack(() => relay.watch()));
  $effect(() => {
    relay.panels++;
    return () => void relay.panels--;
  });

  void plugins.ensure();
  function openPluginPage() {
    app.go('settings');
    void revealSetting('addons', pluginAnchor(RELAY_PLUGIN));
  }
  const phase = $derived(plugins.phase(RELAY_PLUGIN));
  const st = $derived(relay.status);
  /** The relay's row while its package is not there or may not run: that shows in place of the page. */
  const row = $derived(plugins.rows.find((p) => p.id === RELAY_PLUGIN));
  const held = $derived(row?.package && !packageReady(row) ? row : null);
  const chip = $derived(held ? heldChip(held) : null);
  const reading = $derived(pluginPackages.busy.has(RELAY_PLUGIN));
  const uid = $props.id();

  // The fields show what is saved until the user edits them; keyed on the saved primitives.
  let address = $state('');
  let room = $state('');
  let member = $state('');
  const savedAddress = $derived(st?.settings.address ?? null);
  const savedRoom = $derived(st?.settings.room ?? null);
  const savedMember = $derived(st ? (st.settings.member_name ?? '') : null);
  $effect(() => {
    if (savedAddress !== null) address = savedAddress;
  });
  $effect(() => {
    if (savedRoom !== null) room = savedRoom;
  });
  $effect(() => {
    if (savedMember !== null) member = savedMember;
  });
  let password = $state('');
  let token = $state('');
  let linkText = $state('');

  /** The backend's refusal for the field that was saved last. */
  let errors = $state<{ address?: string; room?: string; member?: string; password?: string; token?: string; team?: string; when?: string; other?: string }>({});

  async function save(patch: Parameters<typeof relay.save>[0], field: keyof typeof errors, pw: string | null = null): Promise<boolean> {
    errors = { ...errors, [field]: undefined };
    try {
      await relay.save(patch, pw);
      return true;
    } catch (e) {
      errors = { ...errors, [field]: toContractError(e).message };
      return false;
    }
  }

  function saveAddress() {
    if (!st || address.trim() === st.settings.address) return;
    void saveNewAddress();
  }
  async function saveNewAddress() {
    const on = !!st?.settings.enabled;
    const saw = !!st?.settings.team;
    if (!(await save({ address: address.trim() }, 'address'))) return;
    if (saw && !relay.status?.settings.team) toast('info', 'See my team off', 'The relay address changed. Turn it on again to connect to the new relay.');
    if (on && !relay.status?.settings.enabled)
      toast('info', 'Relay sharing off', 'The relay address changed. Nothing is sent to the new one until you start sharing again.');
  }
  function saveRoom() {
    if (!st || room.trim() === st.settings.room) return;
    void save({ room: room.trim() }, 'room');
  }
  function saveMember() {
    if (!st) return;
    const v = member.trim() || null;
    if (v === st.settings.member_name) return;
    void save({ member_name: v }, 'member');
  }
  async function savePassword() {
    if (!password) return;
    const pw = password;
    password = '';
    if (await save({}, 'password', pw)) toast('success', 'Room password saved', 'It is kept in your system keyring, not in the settings file.');
  }
  async function removeDoor() {
    if (await save({}, 'password', '')) toast('success', 'Room password removed');
  }

  async function setTeam(on: boolean) {
    errors = { ...errors, team: undefined };
    try {
      await relay.setTeam(on);
    } catch (e) {
      errors = { ...errors, team: toContractError(e).message };
    }
  }

  function setGroup(g: RelayGroup, on: boolean) {
    void save({ groups: { [g]: on } }, 'other');
  }

  async function pasteToken() {
    const t = token;
    token = '';
    if (!t.trim()) return;
    errors = { ...errors, token: undefined };
    try {
      if (await relay.pasteToken(t)) toast('success', 'Signed in to the relay', 'The token is kept in your system keyring.');
    } catch (e) {
      errors = { ...errors, token: toContractError(e).message };
    }
  }

  async function checkLink() {
    const t = linkText;
    linkText = '';
    await relay.openJoinLink(t);
  }

  const status = $derived(st ? statusSentence(st) : null);
  /** The game-closed clock takes the status line's sentence while it runs or after it left. */
  const leave = $derived(leaveView(st?.leave));
  const leaveAfter = $derived(st?.settings.leave_after_min ?? null);
  const team = $derived(st ? teamStatus(st) : null);
  const wasOn = $derived(wasOnText(st));
  const rows = $derived(st ? groupRows(st.groups, st.settings.groups) : []);
  const anySends = $derived(Array.isArray(st?.groups) && st.groups.some((g) => g.sends));
  const preview = $derived(st ? previewBlocks(st.preview, anySends) : null);
  const waiting = $derived(relay.signingIn || !!st?.sign_in.in_progress);
  const otherRelay = $derived(!!st && !st.sign_in.signed_in && !!st.sign_in.token_relay && st.sign_in.token_relay !== st.origin);
  const neverSent = $derived(Array.isArray(st?.never_sent) ? st.never_sent : []);
  const blocks = $derived(status?.blocked ?? []);
  /** What must be filled in before Start sharing does anything (address, room, password, sign-in, data). */
  const startBlock = $derived(st ? setupBlock(st.blocked_by) : null);
  const needs = $derived(st ? needsText(st.blocked_by) : null);
  /** The sign-in and the door are being read from the keyring for another step: not known yet. */
  const checking = $derived(keyringChecking(st));
  const sentCount = $derived(st ? `${st.frames_sent} ${st.frames_sent === 1 ? 'frame' : 'frames'} sent` : '');

  // The parts: only the first that needs something is open, and the next one after it.
  const need = $derived(st?.plugin && !checking ? firstNeeded(st) : null);
  const known = $derived(!!st?.plugin && !checking);
  const lines = $derived(st?.plugin ? partSummary(st, waiting) : null);
  let opened = $state<Record<RelayPart, boolean>>({ join: false, sign_in: false, data: false });
  let root = $state<HTMLElement | null>(null);
  $effect(() => {
    if (!known) return;
    const n = need;
    untrack(() => (opened = { join: n === 'join', sign_in: n === 'sign_in', data: n === 'data' }));
  });

  // Asked for from elsewhere ("Choose what is sent", a join link, what is missing): that part opens
  // and its first field takes the keyboard. Waits for the status, which says what is missing.
  $effect(() => {
    const at = relay.reveal;
    if (!known || held || at.n === relay.revealed) return;
    relay.revealed = at.n;
    const part = at.part ?? untrack(() => need);
    if (!part) return;
    untrack(() => (opened = { ...opened, [part]: true }));
    void tick().then(() => {
      const box = root?.querySelector<HTMLElement>(`#relay-part-${part === 'sign_in' ? 'sign-in' : part}`);
      box?.scrollIntoView({ block: 'start' });
      box?.querySelector<HTMLElement>(':scope > div input:not([disabled]), :scope > div button:not([disabled])')?.focus({ preventScroll: true });
    });
  });

  // A save greys out or removes the control that was used (Stop becomes Start, a finished part
  // closes): the keyboard goes on in the same place, or in the part that opened.
  let last: HTMLElement | null = null;
  const settled = $derived(!relay.busy && !waiting);
  $effect(() => {
    void need;
    if (!settled) return;
    void tick().then(() => {
      const at = document.activeElement;
      if (!last || (at instanceof HTMLElement && at !== document.body && at.checkVisibility())) return;
      const box = last.checkVisibility() ? last : root?.querySelector<HTMLElement>('[data-plugin-section] > div:not([hidden])');
      (box?.querySelector<HTMLElement>('button:not([disabled]), input:not([disabled])') ?? root?.querySelector<HTMLElement>('button:not([disabled])'))?.focus();
    });
  });
</script>

<div
  bind:this={root}
  class="grid gap-3 text-[12px]"
  id={RELAY_SECTION}
  onfocusin={(e) => (last = (e.target as HTMLElement).closest<HTMLElement>('[data-relay-controls], [data-plugin-section] > div'))}
  onpointerdown={() => (last = null)}
>
  {#if !st || phase === 'loading'}
    <!-- Not known yet: nothing, rather than a form that goes away. -->
  {:else if !st.available}
    <p class="text-muted-foreground">Sharing with a relay is not in this version.</p>
  {:else if held}
    <section class="grid gap-1" aria-labelledby="{uid}-held" data-relay-held>
      <div class="flex flex-wrap items-center gap-2">
        <h3 id="{uid}-held" class="text-[13px] font-semibold">Telemetry relay</h3>
        <ToneBadge tone={chip?.tone ?? 'muted'} label={chip?.label ?? 'Not installed'} />
      </div>
      <p class="text-muted-foreground">{RELAY_NOT_INSTALLED}</p>
      {#if held.package && held.package.state !== 'not_installed'}<p class={chip?.tone === 'destructive' ? 'text-destructive' : 'text-warning'} role="status">{sentence(held.package.text)}</p>{/if}
      {#if pluginPackages.errorOf(RELAY_PLUGIN)}<p class="text-destructive" role="alert">{pluginPackages.errorOf(RELAY_PLUGIN)}</p>{/if}
      <!-- What to do about a stopped or held one, and what an old version left, is on its page. -->
      <div class="flex flex-wrap items-center gap-2">
        {#if held.package?.state === 'not_installed'}<Button size="sm" class="pointer-coarse:min-h-11" disabled={reading} onclick={() => void pluginPackages.fromIndex(RELAY_PLUGIN)}>{reading ? 'Reading the official list…' : 'Install…'}</Button>{/if}
        <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={openPluginPage}>Open its plugin page</Button>
      </div>
    </section>
  {:else if phase === 'off' || !st.plugin}
    <PluginOff plugin={RELAY_PLUGIN} name="Telemetry relay" text={st.was_on ? WAS_ON_OFF(st.host) : 'Nothing is sent.'} />
  {:else}
    <!-- Sharing: always open. Only the sentence is announced. -->
    <section class="grid gap-2" aria-labelledby="{uid}-sharing" data-relay-controls>
      <h3 id="{uid}-sharing" class="text-[13px] font-semibold">Share with your team's relay</h3>
      <div class={cn('bg-card flex flex-wrap items-center gap-x-2 gap-y-1 rounded-lg border px-2.5 py-2', status?.view.tone === 'success' && 'border-success/45')}>
        {#if status}
          <ToneBadge tone={status.view.tone} label={status.view.label} />
          <span class="min-w-0 flex-1 basis-40 [overflow-wrap:anywhere]" role="status">{leave && (leave.stay || st.leave?.state === 'left') ? leave.sentence : status.view.sentence}</span>
        {/if}
        <span class="mono text-muted-foreground text-[11.5px]">{sentCount}</span>
      </div>
      {#if st.settings.enabled && blocks.length > 1}
        <ul class="text-muted-foreground list-disc pl-5" aria-label="Still needed before anything is sent">
          {#each blocks.slice(1) as b (b)}<li>{BLOCK_TEXT[b]}</li>{/each}
        </ul>
      {/if}
      {#if errors.other}<p class="text-destructive" role="alert">{errors.other}</p>{/if}
      {#if notice}<RelayAskNotice />{/if}
      {#if wasOn}
        <div class="border-warning/40 bg-warning/5 flex flex-wrap items-center gap-2 rounded-md border px-2.5 py-1.5" data-relay-was-on>
          <p role="status" class="min-w-0 flex-1 basis-40">{wasOn}</p>
          <Button size="sm" variant="ghost" disabled={relay.busy} onclick={() => void relay.dismissWasOn()}>Not now</Button>
        </div>
      {/if}
      <p id="{uid}-start-why" class="text-muted-foreground">
        {#if st.settings.enabled}Stopping keeps your sign-in and choices{#if st.settings.team}, and See my team stays on{/if}. Sign out removes the sign-in.{:else if needs}{needs}{:else}Ready. Starting sends only the kinds of data you turned on, to the room <span class="text-foreground font-medium">{st.settings.room}</span>, only while the game streams.{/if}
      </p>
      <div class="flex flex-wrap gap-2">
        {#if st.settings.enabled}
          <Button variant="outline" class="text-destructive border-destructive/45 hover:text-destructive" disabled={relay.busy} aria-describedby="{uid}-start-why" onclick={() => void relay.setSharing(false)}><Square aria-hidden="true" /> Stop sharing</Button>
        {:else}
          <Button variant={startBlock ? 'secondary' : 'default'} disabled={relay.busy || !!startBlock} aria-describedby="{uid}-start-why" onclick={() => void relay.askStart()}><Play aria-hidden="true" /> Start sharing</Button>
        {/if}
        {#if status?.view.retry}<Button variant="outline" onclick={() => void relay.retry()}><RotateCw aria-hidden="true" /> Try again</Button>{/if}
        {#if startBlock}<Button variant="outline" onclick={() => relay.openWizard('missing')}>{#if relay.slotBuild}Go to what is missing{:else}<Wand aria-hidden="true" /> Set up step by step{/if}</Button>{/if}
      </div>
      <p class="text-warning flex items-start gap-2" role="note"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {RELAY_WARNING}</p>
    </section>

    <!-- See my team: its own switch, apart from sharing. -->
    <section class="grid gap-1.5 border-t pt-2.5" aria-labelledby="{uid}-team-h" data-relay-team>
      <h3 id="{uid}-team-h" class="text-[13px] font-semibold">Your team</h3>
      <SwitchRow id="{uid}-team" size="sm" class="[&_label]:text-[12.5px]" label="See my team" hint={TEAM_NOTE} checked={st.settings.team} disabled={relay.busy} onchange={(v) => void setTeam(v)} />
      <div class={cn(SWITCH_INDENT_SM, 'grid gap-1.5')}>
        <div class="flex flex-wrap items-center gap-x-2 gap-y-1" role="status">
          {#if team}
            <ToneBadge tone={team.tone} label={team.label} />
            <span class="min-w-0 flex-1 basis-40 [overflow-wrap:anywhere]">{team.sentence}</span>
          {/if}
        </div>
        {#if st.settings.team && st.settings.enabled}<p class="text-muted-foreground">{TEAM_LIFE_NOTE}</p>{/if}
        {#if errors.team}<p class="text-destructive" role="alert">{errors.team}</p>{/if}
      </div>
    </section>

    <!-- When the app starts and when the game closes: what happens without a click. -->
    <section class="grid gap-2 border-t pt-2.5" aria-labelledby="{uid}-when-h" data-relay-when>
      <h3 id="{uid}-when-h" class="text-[13px] font-semibold">Starting and leaving</h3>
      <div class="grid gap-1">
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
          <label for="{uid}-on-start" class="min-w-0 flex-1 basis-40 text-[12.5px] font-medium">When the app starts</label>
          <SelectField id="{uid}-on-start" class="min-w-60" options={ON_START_OPTIONS} value={st.settings.on_start} disabled={relay.busy} onchange={(v) => void save({ on_start: v }, 'when')} />
        </div>
        <span class="text-muted-foreground">{ON_START_HINT}</span>
      </div>
      <div class="grid gap-1">
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
          <label for="{uid}-leave" class="min-w-0 flex-1 basis-40 text-[12.5px] font-medium">Leave the room when the game has been closed for</label>
          <SelectField
            id="{uid}-leave"
            class="min-w-32"
            options={leaveOptions(leaveAfter)}
            value={leaveAfter === null ? 'never' : String(leaveAfter)}
            disabled={relay.busy}
            onchange={(v) => void save({ leave_after_min: v === 'never' ? null : Number(v) }, 'when')}
          />
        </div>
        <span class="text-muted-foreground">{LEAVE_HINT}</span>
      </div>
      {#if errors.when}<p class="text-destructive" role="alert">{errors.when}</p>{/if}
    </section>

    <PluginSection title="Relay and room" id="relay-part-join" summary={lines?.join ?? ''} attention={need === 'join'} bind:open={opened.join}>
      <div class="grid gap-2.5">
        <div class="grid gap-1">
          <label for="{uid}-link" class="text-[12.5px] font-medium">Join from a link</label>
          <div class="flex items-center gap-2">
            <div class="relative min-w-0 flex-1">
              <Link class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2" aria-hidden="true" />
              <Input
                id="{uid}-link"
                class="h-8 pl-8 font-mono text-[12px]"
                placeholder="starorg-codex://…"
                autocomplete="off"
                spellcheck={false}
                bind:value={linkText}
                aria-describedby="{uid}-link-hint"
                onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && void checkLink()}
              />
            </div>
            <Button size="sm" variant="outline" disabled={!linkText.trim()} onclick={() => void checkLink()}>Check link</Button>
          </div>
          <span id="{uid}-link-hint" class="text-muted-foreground">Paste a starorg-codex:// join link. You see the relay and room first; nothing changes until you confirm.</span>
        </div>
        <div class="text-muted-foreground flex items-center gap-2.5 text-[11.5px] before:bg-border before:h-px before:flex-1 after:bg-border after:h-px after:flex-1">or fill it in</div>
        <div class="grid gap-1">
          <label for="{uid}-address" class="text-[12.5px] font-medium">Relay address</label>
          <Input
            id="{uid}-address"
            class="h-8 font-mono text-[12px]"
            placeholder="wss://…"
            autocomplete="off"
            spellcheck={false}
            bind:value={address}
            aria-invalid={!!(errors.address || st.address_error)}
            aria-describedby="{uid}-address-hint"
            onblur={saveAddress}
            onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && saveAddress()}
          />
          <span id="{uid}-address-hint" class="text-muted-foreground">The address your team gave you, starting with wss:// or https://.</span>
          {#if errors.address || st.address_error}<span class="text-destructive" role="alert">{errors.address ?? `Relay address: ${st.address_error}.`}</span>{/if}
        </div>
        <div class="grid gap-1">
          <label for="{uid}-room" class="text-[12.5px] font-medium">Room</label>
          <Input
            id="{uid}-room"
            class="h-8 text-[12px]"
            autocomplete="off"
            bind:value={room}
            aria-invalid={!!errors.room}
            onblur={saveRoom}
            onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && saveRoom()}
          />
          {#if errors.room}<span class="text-destructive" role="alert">{errors.room}</span>{/if}
        </div>
        <div class="grid gap-1">
          <label for="{uid}-password" class="text-[12.5px] font-medium">Room password</label>
          <div class="flex flex-wrap items-center gap-2">
            <Input
              id="{uid}-password"
              type="password"
              class="h-8 min-w-0 flex-1 basis-40 text-[12px]"
              placeholder={st.door === 'password' ? 'Saved in your system keyring' : st.door === 'invite' ? 'Invite saved in your system keyring' : ''}
              autocomplete="off"
              bind:value={password}
              aria-invalid={!!errors.password}
              aria-describedby="{uid}-password-hint"
              onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && void savePassword()}
            />
            <Button size="sm" variant="outline" disabled={relay.busy || !password} onclick={() => void savePassword()}>Save password</Button>
          </div>
          <span class="text-muted-foreground">
            <span id="{uid}-password-hint">{#if st.door === 'password'}A password for this room is kept in your system keyring.{:else if st.door === 'invite'}An invite for this room, from a join link, is kept in your system keyring.{:else if checking}Checking your system keyring for a password or invite kept for this room. Type one only to replace it.{:else}Kept in your system keyring, never in the settings file. Not needed when you join from an invite link.{/if}</span>
            {#if st.door}{' '}<button type="button" class="text-primary rounded-sm underline-offset-2 outline-none hover:underline focus-visible:ring-ring/60 focus-visible:ring-2 disabled:opacity-50" disabled={relay.busy} onclick={() => void removeDoor()}>Remove {st.door === 'invite' ? 'invite' : 'password'}</button>{/if}
          </span>
          {#if errors.password}<span class="text-destructive" role="alert">{errors.password}</span>{/if}
        </div>
        <div class="grid gap-1">
          <label for="{uid}-member" class="text-[12.5px] font-medium">Your name in the room <span class="text-muted-foreground font-normal">(optional)</span></label>
          <Input
            id="{uid}-member"
            class="h-8 text-[12px]"
            placeholder="Name from your sign-in"
            autocomplete="off"
            bind:value={member}
            aria-invalid={!!errors.member}
            aria-describedby="{uid}-member-hint"
            onblur={saveMember}
            onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && saveMember()}
          />
          <span id="{uid}-member-hint" class="text-muted-foreground">Leave it empty to use the name from your sign-in.</span>
          {#if errors.member}<span class="text-destructive" role="alert">{errors.member}</span>{/if}
        </div>
        {#if !relay.slotBuild}<Button size="sm" variant="link" class="h-auto w-fit px-0" onclick={() => relay.openWizard('missing')}><Wand aria-hidden="true" /> {entryLabel(st)}</Button>{/if}
      </div>
    </PluginSection>

    <PluginSection title="Sign-in" id="relay-part-sign-in" summary={lines?.sign_in ?? ''} attention={need === 'sign_in' || signInNeeded(st)} bind:open={opened.sign_in}>
      <div class="grid gap-2">
        <p class="text-muted-foreground">The relay uses Discord to know who you are.</p>
        {#if st.sign_in.signed_in && !signInNeeded(st)}
          <div class="flex flex-wrap items-center gap-2">
            <ToneBadge tone="success" label="Signed in" />
            <span>As <span class="font-medium">{st.sign_in.name ?? 'unknown'}</span>{#if expiryText(st.sign_in.expires)}, {expiryText(st.sign_in.expires)}{/if}.</span>
            <Button size="xs" variant="ghost" disabled={relay.busy} onclick={() => void relay.signOut()}>Sign out</Button>
          </div>
        {:else if !st.origin}
          <p class="text-muted-foreground">Enter a valid relay address first.</p>
        {:else if checking && !waiting}
          <p class="text-muted-foreground" role="status">Checking the keyring for your sign-in… Answer its unlock prompt if one is open.</p>
        {:else}
          {#if st.sign_in.signed_in}<p class="text-warning">Your sign-in has ended. Sign in again to go on sharing.</p>{/if}
          {#if otherRelay}<p class="text-warning">Your sign-in is for another relay ({st.sign_in.token_relay}). Sign in again for this one.</p>{/if}
          {#if waiting}
            <div class="flex flex-wrap items-center gap-2" aria-live="polite">
              <span>Waiting for you to finish signing in in your browser…</span>
              <Button size="xs" variant="outline" onclick={() => void relay.cancelSignIn()}>Cancel</Button>
            </div>
          {:else}
            <div class="flex flex-wrap items-center gap-2">
              <Button size="sm" variant="secondary" disabled={relay.busy} onclick={() => void relay.signIn()}><LogIn aria-hidden="true" /> Sign in with Discord</Button>
              <span class="text-muted-foreground">Your browser opens the relay's sign-in page for {st.host}.</span>
            </div>
          {/if}
          {#if st.sign_in.error}<p class="text-destructive" role="alert">{sentence(st.sign_in.error)}</p>{/if}
          <details class="grid gap-1.5">
            <summary class="text-primary w-fit cursor-pointer">Paste a token instead</summary>
            <p class="text-muted-foreground pt-1">Copy a client token from the relay's own page and paste it here. It is kept in your system keyring (or, when there is none, in a file only your user can read) and the field is cleared.</p>
            <div class="flex items-center gap-2">
              <label for="{uid}-token" class="sr-only">Client token</label>
              <Input
                id="{uid}-token"
                type="password"
                class="h-8 min-w-0 flex-1 font-mono text-[12px]"
                autocomplete="off"
                spellcheck={false}
                bind:value={token}
                aria-invalid={!!errors.token}
                onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && void pasteToken()}
              />
              <Button size="sm" variant="outline" disabled={relay.busy || !token.trim()} onclick={() => void pasteToken()}>Use this token</Button>
            </div>
            {#if errors.token}<p class="text-destructive" role="alert">{errors.token}</p>{/if}
          </details>
        {/if}
      </div>
    </PluginSection>

    <PluginSection title="What is sent" id="relay-part-data" summary={lines?.data ?? ''} attention={need === 'data'} bind:open={opened.data}>
      <div class="grid gap-1.5">
        <p class="text-muted-foreground">Each kind is off until you turn it on. Only the fields listed are copied.</p>
        {#each rows as r (r.group)}
          <div class="grid gap-0.5 border-t pt-1.5 first-of-type:border-t-0">
            <SwitchRow id="{uid}-g-{r.group}" size="sm" class="[&_label]:text-[12.5px]" label={r.label} hint={r.hint} checked={r.on && !r.disabled} disabled={relay.busy || r.disabled} onchange={(v) => setGroup(r.group, v)} />
            {#if r.note}<p class={[SWITCH_INDENT_SM, 'text-[12px]', r.warn ? 'text-warning' : 'text-muted-foreground']}>{r.note}</p>{/if}
            {#if r.fields.length}
              <details class={[SWITCH_INDENT_SM, 'text-[12px]']}>
                <summary class="text-muted-foreground w-fit cursor-pointer">Fields sent ({r.fields.length})</summary>
                <ul class="mono grid gap-0.5 pt-1 [overflow-wrap:anywhere]">
                  {#each r.fields as f (f)}
                    {@const p = fieldParts(f)}
                    <li><span class="text-muted-foreground">{p.kind}</span>{' '}{p.path}</li>
                  {/each}
                </ul>
              </details>
            {/if}
          </div>
        {/each}
        <details class="pt-2">
          <summary class="w-fit cursor-pointer text-[12.5px] font-medium">Never sent</summary>
          <ul class="text-muted-foreground list-disc pt-1 pl-5">
            {#each neverSent as n (n)}<li>{n}</li>{/each}
          </ul>
        </details>
        <details class="pt-1">
          <summary class="w-fit cursor-pointer text-[12.5px] font-medium">Preview the next frame</summary>
          <div class="grid gap-1 pt-1">
            <span class="text-muted-foreground">Exactly what would be sent next, read again once a second.</span>
            {#if preview && 'empty' in preview}
              <p class="mono bg-background/60 rounded-md border p-2">{preview.empty}</p>
            {:else if preview}
              {#each preview.blocks as b (b.kind)}
                <div class="grid gap-0.5">
                  <span class="text-muted-foreground">{b.kind}</span>
                  <pre class="mono bg-background/60 max-h-72 overflow-auto rounded-md border p-2 text-[11.5px] leading-relaxed whitespace-pre-wrap [overflow-wrap:anywhere]">{b.json}</pre>
                </div>
              {/each}
            {/if}
          </div>
        </details>
      </div>
    </PluginSection>
  {/if}
</div>
