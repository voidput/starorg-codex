<script lang="ts">
  /**
   * "Set up relay sharing": a five-step wizard for joining a team's telemetry relay
   * (docs/user-guide.md "Share with a relay", docs/plans/specs/telemetry-relay.md). Mounted once
   * in App.svelte; opened by `relay.openWizard()` from the Relay card in Settings and from the
   * Live telemetry strip while the relay is off. The browser mock opens it at start with
   * `?telemetry=on&relay=wizard`.
   *
   * Steps (lib/relaywizard.ts): relay (address, or a join link checked first and accepted only
   * with "Use this relay"), room (name, password unless an invite is kept, optional name),
   * sign-in (skipped forward when already signed in to this relay), what to send (every group
   * as saved, all off at first, with its exact fields) and review. Each Next saves its step
   * through the relay store; Back keeps what was typed. Sharing is turned on only by the review's
   * "Turn on sharing". Closing before the end keeps what was saved, turns nothing on and says so.
   */
  import { tick, untrack } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import LogIn from '@lucide/svelte/icons/log-in';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import SwitchRow, { SWITCH_INDENT_SM } from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { inTauri, toContractError } from '@/lib/contract/client';
  import type { RelayGroup, RelayLinkCheck } from '@/lib/contract/relay';
  import { BLOCK_TEXT, RELAY_WARNING, expiryText, fieldParts, groupRows, joinModel, signInNeeded, statusSentence } from '@/lib/relay';
  import {
    WIZARD_STEPS,
    STEP_TITLE,
    closeText,
    doorChecking,
    doorKept,
    entryLabel,
    finishLabel,
    firstMissingStep,
    initialDraft,
    looksLikeJoinLink,
    missingFor,
    nextStep,
    prevStep,
    reviewRows,
    sendsText,
    stepDone,
    stepLabel,
    wizardFromUrl,
    type WizardDraft,
    type WizardStep,
  } from '@/lib/relaywizard';
  import { sentence } from '@/lib/plugins';
  import { relay } from '@/lib/stores/relay.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  const uid = $props.id();
  const st = $derived(relay.status);
  const open = $derived(relay.wizardOpen);

  let step = $state<WizardStep>('relay');
  /** 'done': after the final button, the live status and Done. */
  let phase = $state<'steps' | 'done'>('steps');
  let draft = $state<WizardDraft>(initialDraft(null));
  let title = $state('Set up relay sharing');
  /** Reached the end ("Turn on sharing" or "Save without turning on"): closing says nothing more. */
  let finished = false;
  /** The draft was filled from the saved settings once since opening. */
  let seeded = false;
  /** Sharing was on when it opened. */
  let wasOn = false;
  const firstStep = (): WizardStep => (relay.wizardAt === 'missing' ? firstMissingStep(relay.status) : relay.wizardAt);
  let saving = $state(false);
  let errors = $state<{ address?: string; room?: string; token?: string; link?: string; other?: string }>({});
  let linkText = $state('');
  let linkCheck = $state.raw<{ link: string; check: RelayLinkCheck } | null>(null);
  let linkUsed = $state<string | null>(null);
  let token = $state('');
  let headingRef = $state<HTMLElement | null>(null);

  // In the browser mock, `?relay=wizard` opens it at start.
  $effect(() => {
    if (!inTauri() && wizardFromUrl(window.location.search)) untrack(() => relay.openWizard());
  });

  // Opening starts afresh at the asked step (the first missing one from "Set up") and reads the status once a second while open.
  $effect(() => {
    if (!open) return;
    return untrack(() => {
      step = firstStep();
      wasOn = !!relay.status?.settings.enabled;
      phase = 'steps';
      finished = false;
      seeded = false;
      errors = {};
      linkText = '';
      linkCheck = null;
      linkUsed = null;
      token = '';
      title = entryLabel(relay.status);
      draft = initialDraft(relay.status);
      seeded = !!relay.status;
      return relay.watch();
    });
  });

  // The status may arrive after the dialog opened: fill the fields from it once.
  const loaded = $derived(!!st);
  $effect(() => {
    if (open && loaded && !seeded)
      untrack(() => {
        draft = initialDraft(relay.status);
        title = entryLabel(relay.status);
        step = firstStep();
        wasOn = !!relay.status?.settings.enabled;
        seeded = true;
      });
  });

  // Focus the step's heading when the step changes, so a screen reader reads where it is.
  $effect(() => {
    void step;
    void phase;
    if (!open || !loaded) return;
    void tick().then(() => headingRef?.focus());
  });

  const missing = $derived(phase === 'steps' ? missingFor(step, st, draft) : null);
  const stepIndex = $derived(WIZARD_STEPS.indexOf(step));
  const rows = $derived(st ? groupRows(st.groups, draft.groups) : []);
  const neverSent = $derived(Array.isArray(st?.never_sent) ? st.never_sent : []);
  const waiting = $derived(relay.signingIn || !!st?.sign_in.in_progress);
  const otherRelay = $derived(!!st && !st.sign_in.signed_in && !!st.sign_in.token_relay && st.sign_in.token_relay !== st.origin);
  const kept = $derived(st ? doorKept(st, draft) : false);
  const checkingDoor = $derived(st ? doorChecking(st, draft) : false);
  const link = $derived(linkCheck ? joinModel(linkCheck.check) : null);
  const status = $derived(st ? statusSentence(st) : null);

  function setOpen(v: boolean) {
    if (v || saving) return;
    if (relay.signingIn) void relay.cancelSignIn();
    if (!finished) toast('info', 'Relay setup closed', closeText(!!relay.status?.settings.enabled, wasOn));
    relay.closeWizard();
  }

  /** Save through the store; the backend's own words on failure. */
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

  /** Save the current step's fields (only what changed). False keeps the user on the step. */
  async function saveStep(): Promise<boolean> {
    const s = relay.status;
    if (!s) return false;
    if (step === 'relay') {
      const a = draft.address.trim();
      if (a !== s.settings.address && !(await save({ address: a }, 'address'))) return false;
      const now = relay.status!;
      draft.address = now.settings.address;
      if (now.address_error) {
        errors = { ...errors, address: `Relay address: ${now.address_error}.` };
        return false;
      }
      return true;
    }
    if (step === 'room') {
      const patch: Parameters<typeof relay.save>[0] = {};
      const r = draft.room.trim();
      if (r !== s.settings.room) patch.room = r;
      const m = draft.member.trim() || null;
      if (m !== s.settings.member_name) patch.member_name = m;
      const pw = draft.password || null;
      if (Object.keys(patch).length || pw) {
        if (!(await save(patch, 'room', pw))) return false;
        if (pw) draft.password = '';
      }
      draft.room = relay.status!.settings.room;
      return true;
    }
    if (step === 'groups') {
      const changed = (Object.keys(draft.groups) as RelayGroup[]).some((g) => draft.groups[g] !== s.settings.groups[g]);
      if (changed) return save({ groups: { ...draft.groups } }, 'other');
      return true;
    }
    return true;
  }

  async function next() {
    if (missing || saving) return;
    saving = true;
    try {
      if (!(await saveStep())) return;
      // What the backend kept may still leave something missing (a password it did not keep).
      if (missingFor(step, relay.status, draft)) return;
      const n = nextStep(step, relay.status);
      if (n) step = n;
    } finally {
      saving = false;
    }
  }

  function back() {
    const p = prevStep(step);
    if (p) step = p;
  }

  async function finish(turnOn: boolean) {
    saving = true;
    try {
      if (turnOn && !relay.status?.settings.enabled) {
        if (!(await save({ enabled: true }, 'other'))) return;
      }
      finished = true;
      phase = 'done';
    } finally {
      saving = false;
    }
  }

  async function checkLink(text = linkText) {
    errors = { ...errors, link: undefined };
    linkCheck = null;
    try {
      linkCheck = await relay.checkLink(text);
    } catch (e) {
      errors = { ...errors, link: toContractError(e).message };
    }
  }

  function linkFromAddress() {
    linkText = draft.address.trim();
    draft.address = relay.status?.settings.address ?? '';
    void checkLink();
  }

  async function useLink() {
    const l = linkCheck;
    if (!l || link?.kind !== 'join') return;
    saving = true;
    errors = { ...errors, link: undefined, address: undefined };
    try {
      const s = await relay.acceptLink(l.link);
      draft.address = s.settings.address;
      draft.room = s.settings.room;
      linkUsed = `Filled in from the link: ${link.host}, room ${link.room}.${link.pauseText ? ' Sharing was turned off until you turn it on for this room.' : ''}`;
      linkCheck = null;
      linkText = '';
    } catch (e) {
      errors = { ...errors, link: toContractError(e).message };
    } finally {
      saving = false;
    }
  }

  async function pasteToken() {
    const t = token;
    token = '';
    if (!t.trim()) return;
    errors = { ...errors, token: undefined };
    try {
      await relay.pasteToken(t);
    } catch (e) {
      errors = { ...errors, token: toContractError(e).message };
    }
  }

  function setGroup(g: RelayGroup, on: boolean) {
    draft.groups = { ...draft.groups, [g]: on };
  }
</script>

<Dialog.Root bind:open={() => open, setOpen}>
  <Dialog.Content
    class="sm:max-w-xl"
    showCloseButton={!saving}
    onOpenAutoFocus={(e: Event) => {
      e.preventDefault();
      headingRef?.focus();
    }}
  >
    <Dialog.Header>
      <Dialog.Title>{title}</Dialog.Title>
      <Dialog.Description>Share the live data you choose with your team's relay. Each step is saved when you click Next. {sendsText(!!st?.settings.enabled)}</Dialog.Description>
    </Dialog.Header>

    {#if !st}
      <Skeleton class="h-24 w-full" />
    {:else if phase === 'steps'}
      <nav aria-label="Setup steps" class="grid gap-1.5 text-[12px]">
        <p class="text-muted-foreground font-medium">{stepLabel(step)}</p>
        <ol class="flex flex-wrap gap-x-3 gap-y-1">
          {#each WIZARD_STEPS as s, i (s)}
            {@const done = stepDone(s, st)}
            <li class={['flex items-center gap-1', s === step ? 'text-foreground font-medium' : 'text-muted-foreground']} aria-current={s === step ? 'step' : undefined}>
              <span class={['inline-flex size-4 shrink-0 items-center justify-center rounded-full border text-[10px]', s === step && 'border-primary text-primary', done && s !== step && 'border-success text-success']} aria-hidden="true">
                {#if done && s !== step}<Check class="size-2.5" />{:else}{i + 1}{/if}
              </span>
              {STEP_TITLE[s]}{#if done && s !== step}<span class="sr-only">{' '}(done)</span>{/if}
            </li>
          {/each}
        </ol>
      </nav>

      <section class="grid gap-3 text-[12.5px] [overflow-wrap:anywhere]" aria-labelledby="{uid}-h">
        <h3 id="{uid}-h" bind:this={headingRef} tabindex="-1" class="focus-visible:ring-ring/60 rounded-sm text-[14px] font-semibold outline-none focus-visible:ring-2">
          {#if step === 'relay'}Which relay?{:else if step === 'room'}Which room?{:else if step === 'sign_in'}Sign in to the relay{:else if step === 'groups'}What to send{:else}Check and turn on{/if}
        </h3>

        {#if step === 'relay'}
          <p class="text-muted-foreground">Your team gives you the relay's address, or a join link that fills in the address and the room.</p>
          <div class="grid gap-1">
            <label for="{uid}-address" class="font-medium">Relay address</label>
            <Input
              id="{uid}-address"
              class="h-8 font-mono text-[12px]"
              autocomplete="off"
              spellcheck={false}
              bind:value={draft.address}
              aria-invalid={!!(errors.address || st.address_error)}
              aria-describedby="{uid}-address-hint"
              onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && void next()}
            />
            <span id="{uid}-address-hint" class="text-muted-foreground">Starts with wss:// or https://, for example wss://relay.example.org.</span>
            {#if looksLikeJoinLink(draft.address)}
              <Button size="xs" variant="outline" class="w-fit" onclick={linkFromAddress}>Check it as a join link</Button>
            {/if}
            {#if errors.address}<span class="text-destructive" role="alert">{errors.address}</span>{:else if st.address_error && draft.address.trim() === st.settings.address}<span class="text-destructive" role="alert">Relay address: {st.address_error}.</span>{/if}
          </div>

          <div class="grid gap-1.5 rounded-md border px-3 py-2">
            <label for="{uid}-link" class="font-medium">Or paste a join link</label>
            <div class="flex flex-wrap items-center gap-2">
              <Input
                id="{uid}-link"
                class="h-8 min-w-0 flex-1 basis-56 font-mono text-[12px]"
                autocomplete="off"
                spellcheck={false}
                bind:value={linkText}
                aria-describedby="{uid}-link-hint"
                onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && void checkLink()}
              />
              <Button size="sm" variant="outline" disabled={!linkText.trim() || saving} onclick={() => void checkLink()}>Check link</Button>
            </div>
            <span id="{uid}-link-hint" class="text-muted-foreground">A starorg-codex:// link from your team. You see the relay and room first; nothing changes until you click Use this relay.</span>
            {#if errors.link}<p class="text-destructive" role="alert">{errors.link}</p>{/if}
            {#if link?.kind === 'refused'}
              <p class="text-destructive" role="alert">{link.message} Nothing was changed.</p>
            {:else if link?.kind === 'join'}
              <div class="grid gap-2 rounded-md border px-3 py-2" role="group" aria-label="The relay in this link">
                <span class="text-muted-foreground text-[12px]">Relay</span>
                <span class="mono text-lg font-semibold" data-relay-host>{link.host}</span>
                <span class="mono text-muted-foreground text-[12px]">{link.relay}</span>
                <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
                  <dt class="text-muted-foreground">Room</dt>
                  <dd class="font-medium">{link.room}</dd>
                  <dt class="text-muted-foreground">Invite</dt>
                  <dd>{link.inviteText}</dd>
                </dl>
                {#if link.replaceText}<p class="text-warning">{link.replaceText}</p>{/if}
                {#if link.pauseText}<p class="text-warning">{link.pauseText}</p>{/if}
                <p class="text-muted-foreground">Only use links from people you trust: the relay's operator and everyone in the room can read what you send once you share.</p>
                <div class="flex flex-wrap gap-2">
                  <Button size="sm" disabled={saving} onclick={() => void useLink()}>Use this relay</Button>
                  <Button size="sm" variant="ghost" disabled={saving} onclick={() => (linkCheck = null)}>Not this one</Button>
                </div>
              </div>
            {/if}
            {#if linkUsed}<p class="text-success" role="status">{linkUsed}</p>{/if}
          </div>
        {:else if step === 'room'}
          <p class="text-muted-foreground">The room your team shares on <span class="mono font-medium">{st.host}</span>.</p>
          <div class="grid gap-1">
            <label for="{uid}-room" class="font-medium">Room name</label>
            <Input id="{uid}-room" class="h-8 text-[12px]" autocomplete="off" bind:value={draft.room} aria-invalid={!!errors.room} />
          </div>
          {#if kept && st.door === 'invite'}
            <p class="text-muted-foreground">The invite from your join link lets you in, so no password is needed. It is kept in your system keyring.</p>
          {:else}
            <div class="grid gap-1">
              <label for="{uid}-password" class="font-medium">Room password</label>
              <Input id="{uid}-password" type="password" class="h-8 max-w-72 text-[12px]" autocomplete="off" bind:value={draft.password} aria-describedby="{uid}-password-hint" />
              <span id="{uid}-password-hint" class="text-muted-foreground">
                {#if kept && st.door === 'password'}A password for this room is kept in your system keyring. Type a new one only to replace it.{:else if checkingDoor}Checking your system keyring for a password or invite kept for this room. Type one only to replace it.{:else}Kept in your system keyring, never in the settings file.{/if}
              </span>
            </div>
          {/if}
          <div class="grid gap-1">
            <label for="{uid}-member" class="font-medium">Your name in the room (optional)</label>
            <Input id="{uid}-member" class="h-8 max-w-72 text-[12px]" autocomplete="off" bind:value={draft.member} aria-describedby="{uid}-member-hint" />
            <span id="{uid}-member-hint" class="text-muted-foreground">Leave it empty to use the name from your sign-in.</span>
          </div>
          {#if errors.room}<p class="text-destructive" role="alert">{errors.room}</p>{/if}
        {:else if step === 'sign_in'}
          <p class="text-muted-foreground">The relay uses Discord to know who you are. Everyone in the room sees your Discord user id and server nickname.</p>
          {#if st.sign_in.signed_in && !signInNeeded(st)}
            <div class="flex flex-wrap items-center gap-2">
              <ToneBadge tone="success" label="Signed in" />
              <span>As <span class="font-medium">{st.sign_in.name ?? 'unknown'}</span>{#if expiryText(st.sign_in.expires)}, {expiryText(st.sign_in.expires)}{/if}.</span>
              <Button size="xs" variant="ghost" disabled={relay.busy} onclick={() => void relay.signOut()}>Sign out</Button>
            </div>
          {:else}
            {#if st.sign_in.signed_in}<p class="text-warning">Your sign-in to {st.host}{st.sign_in.name ? ` as ${st.sign_in.name}` : ''} has ended. Sign in again to go on sharing.</p>{/if}
            {#if otherRelay}<p class="text-warning">Your sign-in is for another relay ({st.sign_in.token_relay}). Sign in again for this one.</p>{/if}
            {#if waiting}
              <div class="flex flex-wrap items-center gap-2" aria-live="polite">
                <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
                <span>Waiting for you to finish signing in in your browser…</span>
                <Button size="sm" variant="outline" onclick={() => void relay.cancelSignIn()}>Cancel</Button>
              </div>
            {:else}
              <div class="flex flex-wrap items-center gap-2">
                <Button disabled={relay.busy} onclick={() => void relay.signIn()}><LogIn aria-hidden="true" /> Sign in with Discord</Button>
                <span class="text-muted-foreground">Your browser opens the relay's sign-in page for {st.host}.</span>
              </div>
            {/if}
            {#if st.sign_in.error}<p class="text-destructive" role="alert">{sentence(st.sign_in.error)}</p>{/if}
            <details class="grid gap-1.5">
              <summary class="text-primary w-fit cursor-pointer">Paste a token instead</summary>
              <p class="text-muted-foreground pt-1">Copy a client token from the relay's own page and paste it here. It is kept in your system keyring (or, when there is none, in a file only your user can read) and the field is cleared.</p>
              <div class="flex flex-wrap items-center gap-2">
                <label for="{uid}-token" class="sr-only">Client token</label>
                <Input
                  id="{uid}-token"
                  type="password"
                  class="h-8 min-w-0 flex-1 basis-56 font-mono text-[12px]"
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
        {:else if step === 'groups'}
          <p class="text-muted-foreground">Each kind is off until you turn it on. Only the fields listed are copied, and only while the game streams to Live telemetry.</p>
          <div class="grid gap-2">
            {#each rows as r (r.group)}
              <div class="grid gap-0.5">
                <SwitchRow id="{uid}-g-{r.group}" size="sm" label={r.label} hint={r.hint} checked={r.on && !r.disabled} disabled={saving || r.disabled} onchange={(v) => setGroup(r.group, v)} />
                {#if r.note}<p class={[SWITCH_INDENT_SM, 'text-[12px]', r.warn ? 'text-warning' : 'text-muted-foreground']}>{r.note}</p>{/if}
                {#if r.fields.length}
                  <details class={[SWITCH_INDENT_SM, 'text-[12px]']} open={r.on}>
                    <summary class="text-muted-foreground w-fit cursor-pointer">Fields sent ({r.fields.length})</summary>
                    <ul class="mono grid gap-0.5 pt-1">
                      {#each r.fields as f (f)}
                        {@const p = fieldParts(f)}
                        <li><span class="text-muted-foreground">{p.kind}</span> {p.path}</li>
                      {/each}
                    </ul>
                  </details>
                {/if}
              </div>
            {/each}
          </div>
          <div class="grid gap-1 text-[12px]">
            <span class="font-medium" id="{uid}-never">Never sent</span>
            <ul class="text-muted-foreground list-disc pl-5" aria-labelledby="{uid}-never">
              {#each neverSent as n (n)}<li>{n}</li>{/each}
            </ul>
          </div>
          {#if errors.other}<p class="text-destructive" role="alert">{errors.other}</p>{/if}
        {:else}
          <dl class="grid grid-cols-[minmax(0,auto)_1fr_auto] items-baseline gap-x-3 gap-y-1.5">
            {#each reviewRows(st) as r (r.label)}
              <dt class="text-muted-foreground">{r.label}</dt>
              <dd class={['font-medium', r.label === 'Relay' && 'mono']}>{r.value}</dd>
              <dd><Button size="xs" variant="ghost" aria-label={`Change ${r.label.toLowerCase()}`} onclick={() => (step = r.step)}>Change</Button></dd>
            {/each}
          </dl>
          <p class="text-warning flex items-start gap-1.5" role="note"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {RELAY_WARNING}</p>
          {#if st.settings.enabled}
            <p class="text-muted-foreground">Sharing is on already, with these settings.</p>
          {:else}
            <p class="text-muted-foreground">Everything above is saved. Sharing stays off until you click Turn on sharing. Data is then sent only while the game streams to Live telemetry.</p>
          {/if}
          {#if errors.other}<p class="text-destructive" role="alert">{errors.other}</p>{/if}
        {/if}
      </section>

      <p id="{uid}-missing" class={['text-[12px]', missing ? 'text-muted-foreground' : 'sr-only']} aria-live="polite">{missing ?? ''}</p>

      <Dialog.Footer>
        {#if stepIndex > 0}<Button variant="ghost" disabled={saving} onclick={back}>Back</Button>{/if}
        <span class="hidden flex-1 sm:block"></span>
        {#if step === 'review'}
          {#if !st.settings.enabled}<Button variant="outline" disabled={saving} onclick={() => void finish(false)}>Save without turning on</Button>{/if}
          <Button disabled={saving} aria-busy={saving} onclick={() => void finish(true)}>
            {#if saving}<LoaderCircle class="animate-spin" aria-hidden="true" />Saving…{:else}{finishLabel(st.settings.enabled)}{/if}
          </Button>
        {:else}
          <Button disabled={!!missing || saving || waiting} aria-busy={saving} aria-describedby={missing ? `${uid}-missing` : undefined} onclick={() => void next()}>
            {#if saving}<LoaderCircle class="animate-spin" aria-hidden="true" />Saving…{:else}Next{/if}
          </Button>
        {/if}
      </Dialog.Footer>
    {:else}
      <section class="grid gap-3 text-[12.5px] [overflow-wrap:anywhere]" aria-labelledby="{uid}-h">
        <h3 id="{uid}-h" bind:this={headingRef} tabindex="-1" class="focus-visible:ring-ring/60 rounded-sm text-[14px] font-semibold outline-none focus-visible:ring-2">
          {!st.settings.enabled ? 'Saved. Sharing is off' : st.publisher.state === 'connected' ? 'Sharing is on' : 'Sharing is turned on. Nothing is sent yet'}
        </h3>
        {#if status}
          <div class="grid gap-1" aria-live="polite">
            <div class="flex flex-wrap items-center gap-2">
              <ToneBadge tone={status.view.tone} label={status.view.label} />
              <span>{status.view.sentence}</span>
              {#if status.view.retry}<Button size="xs" variant="outline" onclick={() => void relay.retry()}><RotateCw aria-hidden="true" /> Retry</Button>{/if}
              {#if status.view.signIn}<Button size="xs" variant="outline" onclick={() => ((phase = 'steps'), (step = 'sign_in'))}><LogIn aria-hidden="true" /> Sign in again</Button>{/if}
              {#if st.publisher.state === 'refused'}<Button size="xs" variant="outline" onclick={() => ((phase = 'steps'), (step = 'room'))}>Check room and password</Button>{/if}
            </div>
            {#if st.settings.enabled && status.blocked.length > 1}
              <ul class="text-muted-foreground list-disc pl-5" aria-label="Still needed before anything is sent">
                {#each status.blocked.slice(1) as b (b)}<li>{BLOCK_TEXT[b]}</li>{/each}
              </ul>
            {/if}
          </div>
        {/if}
        <p class="text-muted-foreground">
          {#if st.settings.enabled}You can change or stop it any time under Cockpit, Sharing, or Settings > Add-ons > Plugins.{:else}Nothing is sent. Start sharing under Cockpit, Sharing, or Settings > Add-ons > Plugins when you are ready.{/if}
        </p>
      </section>
      <Dialog.Footer>
        <Button onclick={() => setOpen(false)}>Done</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
