<script lang="ts">
  /**
   * Settings -> Experimental -> Relay (docs/user-guide.md#telemetry-relay,
   * docs/plans/specs/telemetry-relay.md): shown only while Live telemetry is on. Off by default
   * with an empty address and no suggested host; every data group off. Nothing is sent unless
   * the switch is on, an address, a room with its password or invite and a sign-in are there,
   * and at least one group that sends something is on (the status line says what is missing).
   *
   * Sign-in is the relay's Discord flow in the system browser, with a pasted client token as the
   * fallback (cleared from the field after use). The token stays in the OS keyring; this side
   * only sees the name and expiry. "What is sent" lists each group's exact fields and the next
   * messages as they would leave the PC (read again once a second while this is open).
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import LogIn from '@lucide/svelte/icons/log-in';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import { untrack } from 'svelte';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import SwitchRow, { SWITCH_INDENT_SM } from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { toContractError } from '@/lib/contract/client';
  import type { RelayGroup } from '@/lib/contract/relay';
  import { BLOCK_TEXT, RELAY_SECTION, RELAY_WARNING, expiryText, fieldParts, groupRows, previewBlocks, setupBlock, statusSentence } from '@/lib/relay';
  import Wand from '@lucide/svelte/icons/wand-sparkles';
  import { entryLabel } from '@/lib/relaywizard';
  import { relay } from '@/lib/stores/relay.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  $effect(() => untrack(() => relay.watch()));

  const st = $derived(relay.status);
  const uid = $props.id();
  /** On the Live telemetry page (its own panel) instead of inside a Settings card. */
  let { onpage = false }: { onpage?: boolean } = $props();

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
    void save({ address: address.trim() }, 'address');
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
  const rows = $derived(st ? groupRows(st.groups, st.settings.groups) : []);
  const anySends = $derived(Array.isArray(st?.groups) && st.groups.some((g) => g.sends));
  const preview = $derived(st ? previewBlocks(st.preview, anySends) : null);
  const waiting = $derived(relay.signingIn || !!st?.sign_in.in_progress);
  const otherRelay = $derived(!!st && !st.sign_in.signed_in && !!st.sign_in.token_relay && st.sign_in.token_relay !== st.origin);
  const neverSent = $derived(Array.isArray(st?.never_sent) ? st.never_sent : []);
  const blocks = $derived(status?.blocked ?? []);
  /** What must be filled in before Start sharing does anything (address, room, password, sign-in, data). */
  const startBlock = $derived(st ? setupBlock(st.blocked_by) : null);
</script>

<section class={onpage ? 'grid gap-3 pt-3' : 'grid gap-3 border-t pt-3'} id={RELAY_SECTION} aria-labelledby="{uid}-title">
  <div class="grid gap-0.5">
    <h3 id="{uid}-title" data-slot="card-title" tabindex="-1" class="focus-visible:ring-ring/60 rounded-sm text-[13px] font-medium outline-none focus-visible:ring-2">Relay</h3>
    <p class="text-muted-foreground text-[12px]">Share the live data you choose with your team's own relay. Off until you turn it on, and nothing is chosen for you.</p>
    <Button size="sm" variant="outline" class="mt-1 w-fit" onclick={() => relay.openWizard()}><Wand aria-hidden="true" /> {entryLabel(st)}</Button>
  </div>
  {#if !st}
    <Skeleton class="h-12 w-full" />
  {:else}
    <p class="text-warning flex items-start gap-1.5 text-[12px]" role="note"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {RELAY_WARNING}</p>
    <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 rounded-md border px-3 py-2" role="group" aria-labelledby="{uid}-enabled">
      <div class="grid min-w-48 flex-1 gap-0.5">
        <span id="{uid}-enabled" class="flex flex-wrap items-center gap-2 text-[12.5px] font-medium">
          Sharing
          <ToneBadge tone={st.settings.enabled ? 'success' : 'muted'} label={st.settings.enabled ? 'On' : 'Off'} />
        </span>
        <span class="text-muted-foreground text-[12px]">
          {#if st.settings.enabled}
            Sends only the groups turned on below, only while the game streams. Stopping keeps you signed in; Sign out removes the sign-in.
          {:else}
            Nothing is sent. Starting sends only the groups you turn on below, only while the game streams.
          {/if}
        </span>
      </div>
      {#if st.settings.enabled}
        <Button size="sm" variant="outline" disabled={relay.busy} onclick={() => void setEnabled(false)}><Square aria-hidden="true" /> Stop sharing</Button>
      {:else}
        {#if startBlock}<span id="{uid}-start-why" class="text-muted-foreground text-[12px]">{BLOCK_TEXT[startBlock]}</span>{/if}
        <Button size="sm" disabled={relay.busy || !!startBlock} aria-describedby={startBlock ? `${uid}-start-why` : undefined} onclick={() => void setEnabled(true)}><Play aria-hidden="true" /> Start sharing</Button>
      {/if}
    </div>

    <div class="grid gap-2 text-[12px]">
      <div class="grid gap-1">
        <label for="{uid}-address" class="font-medium">Relay address</label>
        <Input
          id="{uid}-address"
          class="h-7 font-mono text-[12px]"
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
        <label for="{uid}-room" class="font-medium">Room</label>
        <Input
          id="{uid}-room"
          class="h-7 text-[12px]"
          autocomplete="off"
          bind:value={room}
          aria-invalid={!!errors.room}
          onblur={saveRoom}
          onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && saveRoom()}
        />
        {#if errors.room}<span class="text-destructive" role="alert">{errors.room}</span>{/if}
      </div>
      <div class="grid gap-1">
        <label for="{uid}-password" class="font-medium">Room password</label>
        <div class="flex flex-wrap items-center gap-2">
          <Input
            id="{uid}-password"
            type="password"
            class="h-7 max-w-64 text-[12px]"
            autocomplete="off"
            bind:value={password}
            aria-invalid={!!errors.password}
            onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && void savePassword()}
          />
          <Button size="xs" variant="outline" disabled={relay.busy || !password} onclick={() => void savePassword()}>Save password</Button>
          {#if st.door}
            <Button size="xs" variant="ghost" disabled={relay.busy} onclick={() => void removeDoor()}>Remove {st.door === 'invite' ? 'invite' : 'password'}</Button>
          {/if}
        </div>
        <span class="text-muted-foreground">
          {#if st.door === 'password'}A password for this room is kept in your system keyring.{:else if st.door === 'invite'}An invite for this room, from a join link, is kept in your system keyring.{:else}Kept in your system keyring, never in the settings file. Not needed when you join from an invite link.{/if}
        </span>
        {#if errors.password}<span class="text-destructive" role="alert">{errors.password}</span>{/if}
      </div>
      <div class="grid gap-1">
        <label for="{uid}-member" class="font-medium">Your name in the room (optional)</label>
        <Input
          id="{uid}-member"
          class="h-7 max-w-64 text-[12px]"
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
    </div>

    <div class="grid gap-1.5 rounded-md border px-3 py-2 text-[12px]" role="group" aria-labelledby="{uid}-signin">
      <span id="{uid}-signin" class="text-[12.5px] font-medium">Sign-in</span>
      <p class="text-muted-foreground">The relay uses Discord to know who you are. Everyone in the room sees your Discord user id and server nickname.</p>
      {#if st.sign_in.signed_in}
        <div class="flex flex-wrap items-center gap-2">
          <ToneBadge tone="success" label="Signed in" />
          <span>As <span class="font-medium">{st.sign_in.name ?? 'unknown'}</span>{#if expiryText(st.sign_in.expires)}, {expiryText(st.sign_in.expires)}{/if}.</span>
          <Button size="xs" variant="ghost" disabled={relay.busy} onclick={() => void relay.signOut()}>Sign out</Button>
        </div>
      {:else if !st.origin}
        <p>Enter a valid relay address first.</p>
      {:else}
        {#if otherRelay}<p class="text-warning">Your sign-in is for another relay ({st.sign_in.token_relay}). Sign in again for this one.</p>{/if}
        {#if waiting}
          <div class="flex flex-wrap items-center gap-2" aria-live="polite">
            <span>Waiting for you to finish signing in in your browser…</span>
            <Button size="xs" variant="outline" onclick={() => void relay.cancelSignIn()}>Cancel</Button>
          </div>
        {:else}
          <div class="flex flex-wrap items-center gap-2">
            <Button size="sm" disabled={relay.busy} onclick={() => void relay.signIn()}><LogIn aria-hidden="true" /> Sign in with Discord</Button>
            <span class="text-muted-foreground">Your browser opens the relay's sign-in page for {st.host}.</span>
          </div>
        {/if}
        {#if st.sign_in.error}<p class="text-destructive" role="alert">{st.sign_in.error}</p>{/if}
        <details class="grid gap-1.5">
          <summary class="text-primary w-fit cursor-pointer">Paste a token instead</summary>
          <p class="text-muted-foreground pt-1">Copy a client token from the relay's own page and paste it here. It is kept in your system keyring and the field is cleared.</p>
          <div class="flex flex-wrap items-center gap-2">
            <label for="{uid}-token" class="sr-only">Client token</label>
            <Input
              id="{uid}-token"
              type="password"
              class="h-7 max-w-80 font-mono text-[12px]"
              autocomplete="off"
              spellcheck={false}
              bind:value={token}
              aria-invalid={!!errors.token}
              onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && void pasteToken()}
            />
            <Button size="xs" variant="outline" disabled={relay.busy || !token.trim()} onclick={() => void pasteToken()}>Use this token</Button>
          </div>
          {#if errors.token}<p class="text-destructive" role="alert">{errors.token}</p>{/if}
        </details>
      {/if}
    </div>

    {#if status}
      <div class="grid gap-1 text-[12px]" aria-live="polite">
        <div class="flex flex-wrap items-center gap-2">
          <ToneBadge tone={status.view.tone} label={status.view.label} />
          <span>{status.view.sentence}</span>
          {#if status.view.retry}<Button size="xs" variant="outline" onclick={() => void relay.retry()}><RotateCw aria-hidden="true" /> Retry</Button>{/if}
          {#if status.view.signIn && st.origin && !waiting}<Button size="xs" variant="outline" disabled={relay.busy} onclick={() => void relay.signIn()}><LogIn aria-hidden="true" /> Sign in again</Button>{/if}
        </div>
        {#if st.settings.enabled && blocks.length > 1}
          <ul class="text-muted-foreground list-disc pl-5" aria-label="Still needed before anything is sent">
            {#each blocks.slice(1) as b (b)}<li>{BLOCK_TEXT[b]}</li>{/each}
          </ul>
        {/if}
        <span class="text-muted-foreground">{st.frames_sent} {st.frames_sent === 1 ? 'frame' : 'frames'} sent this session.</span>
      </div>
    {/if}
    {#if errors.other}<p class="text-destructive text-[12px]" role="alert">{errors.other}</p>{/if}

    <div class="grid gap-1.5 rounded-md border px-3 py-2" role="group" aria-labelledby="{uid}-sent">
      <div class="grid gap-0.5">
        <span id="{uid}-sent" class="text-[13px] font-semibold">What is sent</span>
        <span class="text-muted-foreground text-[12px]">Each kind is off until you turn it on. Only the fields listed are copied.</span>
      </div>
      {#each rows as r (r.group)}
        <div class="grid gap-0.5">
          <SwitchRow id="{uid}-g-{r.group}" size="sm" class="[&_label]:text-[12.5px]" label={r.label} hint={r.hint} checked={r.on && !r.disabled} disabled={relay.busy || r.disabled} onchange={(v) => setGroup(r.group, v)} />
          {#if r.note}<p class={[SWITCH_INDENT_SM, 'text-[12px]', r.warn ? 'text-warning' : 'text-muted-foreground']}>{r.note}</p>{/if}
          {#if r.fields.length}
            <details class={[SWITCH_INDENT_SM, 'text-[12px]']}>
              <summary class="text-muted-foreground w-fit cursor-pointer">Fields sent ({r.fields.length})</summary>
              <ul class="mono grid gap-0.5 pt-1 [overflow-wrap:anywhere]">
                {#each r.fields as f (f)}
                  {@const p = fieldParts(f)}
                  <li><span class="text-muted-foreground">{p.kind}</span> {p.path}</li>
                {/each}
              </ul>
            </details>
          {/if}
        </div>
      {/each}
      <div class="grid gap-1 pt-1 text-[12px]">
        <span class="font-medium" id="{uid}-never">Never sent</span>
        <ul class="text-muted-foreground list-disc pl-5" aria-labelledby="{uid}-never">
          {#each neverSent as n (n)}<li>{n}</li>{/each}
        </ul>
      </div>
      <div class="grid gap-1 pt-1 text-[12px]">
        <span class="font-medium" id="{uid}-next">Next frame</span>
        <span class="text-muted-foreground">Exactly what would be sent next, read again once a second.</span>
        {#if preview && 'empty' in preview}
          <p class="mono bg-background/60 rounded-md border p-2" aria-labelledby="{uid}-next">{preview.empty}</p>
        {:else if preview}
          {#each preview.blocks as b (b.kind)}
            <div class="grid gap-0.5">
              <span class="text-muted-foreground">{b.kind}</span>
              <pre class="mono bg-background/60 max-h-72 overflow-auto rounded-md border p-2 text-[12px] leading-relaxed whitespace-pre-wrap [overflow-wrap:anywhere]">{b.json}</pre>
            </div>
          {/each}
        {/if}
      </div>
    </div>

    <div class="grid gap-1 text-[12px]">
      <label for="{uid}-link" class="font-medium">Join from a link</label>
      <div class="flex flex-wrap items-center gap-2">
        <Input
          id="{uid}-link"
          class="h-7 max-w-96 font-mono text-[12px]"
          autocomplete="off"
          spellcheck={false}
          bind:value={linkText}
          aria-describedby="{uid}-link-hint"
          onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && void checkLink()}
        />
        <Button size="xs" variant="outline" disabled={!linkText.trim()} onclick={() => void checkLink()}>Check link</Button>
      </div>
      <span id="{uid}-link-hint" class="text-muted-foreground">Paste a starorg-codex:// join link. You see the relay and room first; nothing changes until you confirm.</span>
    </div>
  {/if}
</section>
