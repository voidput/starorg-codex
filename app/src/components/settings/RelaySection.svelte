<script lang="ts">
  /**
   * The Relay settings drawer's content (docs/user-guide.md#telemetry-relay,
   * docs/plans/specs/telemetry-relay.md), shown only while Live telemetry is on. Off by default
   * with an empty address and no suggested host; every data group off. Nothing is sent unless
   * sharing is started, an address, a room with its password or invite and a sign-in are there,
   * and at least one group that sends something is on (the footer says what is missing).
   *
   * Three parts: the status on top (the connection, why nothing is sent, frames sent); the steps
   * in a scrolling body (1 Join: a join link first, or the address, room, password and name;
   * 2 Sign in; 3 What is sent: each group's exact fields, what is never sent, the next frame);
   * the footer with Start sharing (disabled until everything is filled in) or Stop sharing.
   * Stopping keeps the sign-in and the choices; only Sign out removes the sign-in.
   *
   * Sign-in is the relay's Discord flow in the system browser, with a pasted client token as the
   * fallback (cleared from the field after use). The token stays in the OS keyring; this side
   * only sees the name and expiry. The status is read again once a second while this is open
   * ([`relay.watch`]), so the preview is never older than a second.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import LogIn from '@lucide/svelte/icons/log-in';
  import Link from '@lucide/svelte/icons/link';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import Check from '@lucide/svelte/icons/check';
  import Wand from '@lucide/svelte/icons/wand-sparkles';
  import { untrack } from 'svelte';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import SwitchRow, { SWITCH_INDENT_SM } from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { toContractError } from '@/lib/contract/client';
  import type { RelayGroup } from '@/lib/contract/relay';
  import { BLOCK_TEXT, RELAY_SECTION, RELAY_WARNING, expiryText, fieldParts, groupRows, keyringChecking, needsText, previewBlocks, relaySteps, setupBlock, statusSentence, wasOnText } from '@/lib/relay';
  import { entryLabel } from '@/lib/relaywizard';
  import { sentence } from '@/lib/plugins';
  import { relay } from '@/lib/stores/relay.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { cn } from '@/lib/utils';

  $effect(() => untrack(() => relay.watch()));

  const st = $derived(relay.status);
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
  let errors = $state<{ address?: string; room?: string; member?: string; password?: string; token?: string; other?: string }>({});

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
    if ((await save({ address: address.trim() }, 'address')) && on && !relay.status?.settings.enabled)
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

  async function setEnabled(on: boolean) {
    if (!(await save({ enabled: on }, 'other'))) return;
    if (on) toast('success', 'Relay sharing on', 'Data is sent only while the game streams, with the groups you chose.');
    else toast('success', 'Relay sharing off', 'Nothing is sent. You stay signed in to the relay.');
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
      await relay.pasteToken(t);
      toast('success', 'Signed in to the relay', 'The token is kept in your system keyring.');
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
  const steps = $derived(relaySteps(st));
  /** The sign-in and the door are being read from the keyring for another step: not known yet. */
  const checking = $derived(keyringChecking(st));
  const sentCount = $derived(st ? `${st.frames_sent} ${st.frames_sent === 1 ? 'frame' : 'frames'} sent` : '');
</script>

{#snippet stepHead(n: number, done: boolean | null, title: string, id: string)}
  <!-- done null: not known while the keyring is being read; neither done nor to do. -->
  <h3 {id} class="flex items-center gap-2 text-[13px] font-semibold">
    <span class={cn('mono grid size-[18px] place-items-center rounded-full text-[10.5px] font-semibold', done ? 'bg-success/20 text-success' : done === null ? 'text-muted-foreground border border-dashed' : 'bg-secondary text-foreground/80 border')} aria-hidden="true">
      {#if done}<Check class="size-3" />{:else}{n}{/if}
    </span>
    {title}
    {#if done}<span class="sr-only">(done)</span>{:else if done === null}<span class="sr-only">(checking)</span>{/if}
  </h3>
{/snippet}

<div class="flex min-h-0 flex-1 flex-col" id={RELAY_SECTION}>
  {#if !st}
    <div class="grid gap-2 p-4"><Skeleton class="h-9 w-full" /><Skeleton class="h-40 w-full" /></div>
  {:else}
    <!-- Status: the connection, or why nothing is sent; only the sentence is announced. -->
    <div class="grid gap-1.5 border-b px-4 pb-3 text-[12px]">
      <div class={cn('bg-card flex flex-wrap items-center gap-x-2 gap-y-1 rounded-lg border px-2.5 py-2', st.publisher.state === 'connected' && 'border-success/45')}>
        {#if status}
          <ToneBadge tone={status.view.tone} label={status.view.label} />
          <span class="min-w-0 flex-1 basis-40" role="status">{status.view.sentence}</span>
        {/if}
        <span class="mono text-muted-foreground text-[11.5px]">{sentCount}</span>
      </div>
      {#if status && (status.view.retry || (status.view.signIn && st.origin && !waiting))}
        <div class="flex flex-wrap gap-2">
          {#if status.view.retry}<Button size="xs" variant="outline" onclick={() => void relay.retry()}><RotateCw aria-hidden="true" /> Retry</Button>{/if}
          {#if status.view.signIn && st.origin && !waiting}<Button size="xs" variant="outline" disabled={relay.busy} onclick={() => void relay.signIn()}><LogIn aria-hidden="true" /> Sign in again</Button>{/if}
        </div>
      {/if}
      {#if st.settings.enabled && blocks.length > 1}
        <ul class="text-muted-foreground list-disc pl-5" aria-label="Still needed before anything is sent">
          {#each blocks.slice(1) as b (b)}<li>{BLOCK_TEXT[b]}</li>{/each}
        </ul>
      {/if}
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto px-4 text-[12px]">
      <!-- 1 Join -->
      <section class="grid gap-2.5 border-b py-3.5" aria-labelledby="{uid}-s1">
        <div class="grid gap-0.5">
          {@render stepHead(1, steps.join, "Join your team's relay", `${uid}-s1`)}
          <p class="text-muted-foreground">Share the live data you choose with your team's own relay. Off until you start it, and nothing is chosen for you.</p>
        </div>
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
        <Button size="sm" variant="link" class="h-auto w-fit px-0" onclick={() => relay.openWizard()}><Wand aria-hidden="true" /> {entryLabel(st)}</Button>
      </section>

      <!-- 2 Sign in -->
      <section class="grid gap-2 border-b py-3.5" aria-labelledby="{uid}-s2">
        <div class="grid gap-0.5">
          {@render stepHead(2, steps.signIn, 'Sign in', `${uid}-s2`)}
          <p class="text-muted-foreground">The relay uses Discord to know who you are.</p>
        </div>
        {#if st.sign_in.signed_in}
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
            <p class="text-muted-foreground pt-1">Copy a client token from the relay's own page and paste it here. It is kept in your system keyring and the field is cleared.</p>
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
        <p class="text-warning bg-warning/5 border-warning/30 flex items-start gap-2 rounded-lg border px-2.5 py-2" role="note"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {RELAY_WARNING}</p>
      </section>

      <!-- 3 What is sent -->
      <section class="grid gap-1.5 py-3.5" aria-labelledby="{uid}-s3">
        <div class="grid gap-0.5">
          {@render stepHead(3, steps.data, 'What is sent', `${uid}-s3`)}
          <p class="text-muted-foreground">Each kind is off until you turn it on. Only the fields listed are copied.</p>
        </div>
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
      </section>
    </div>

    <!-- Footer: Start or Stop, with what is still missing. -->
    <div class="bg-card/60 grid gap-2 border-t px-4 py-3 text-[12px]">
      {#if errors.other}<p class="text-destructive" role="alert">{errors.other}</p>{/if}
      {#if st.settings.enabled}
        <p class="text-muted-foreground">Stopping keeps your sign-in and choices. Sign out removes the sign-in.</p>
        <Button variant="outline" class="text-destructive border-destructive/45 hover:text-destructive w-full" disabled={relay.busy} onclick={() => void setEnabled(false)}><Square aria-hidden="true" /> Stop sharing</Button>
      {:else}
        {#if wasOn}
          <div class="border-warning/40 bg-warning/5 flex flex-wrap items-center gap-2 rounded-md border px-2.5 py-1.5" data-relay-was-on>
            <p role="status" class="min-w-0 flex-1 basis-40">{wasOn}</p>
            <Button size="sm" variant="ghost" disabled={relay.busy} onclick={() => void relay.dismissWasOn()}>Not now</Button>
          </div>
        {/if}
        <p id="{uid}-start-why" class="text-muted-foreground">
          {#if needs}{needs}{:else}Ready. Starting sends only the kinds of data you turned on, to the room <span class="text-foreground font-medium">{st.settings.room}</span>, only while the game streams.{/if}
        </p>
        <Button class="w-full" variant={startBlock ? 'secondary' : 'default'} disabled={relay.busy || !!startBlock} aria-describedby="{uid}-start-why" onclick={() => void setEnabled(true)}><Play aria-hidden="true" /> Start sharing</Button>
      {/if}
    </div>
  {/if}
</div>
