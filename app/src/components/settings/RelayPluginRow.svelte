<script lang="ts">
  /**
   * The telemetry relay's part of its Plugins row: the relay's address, the sign-in, what is
   * sent, and the next step as a button. It copies nothing: the setup is the wizard
   * (RelayWizard.svelte), the sign-in, Start and Stop the relay store's. Nothing while the plugin
   * is off, but the question about sharing left on before an update.
   * `stamp` is the row's state as text: when it changes, the relay's status is read again.
   */
  import { tick, untrack } from 'svelte';
  import { Button } from '@/components/ui/button';
  import { sentence } from '@/lib/plugins';
  import { WAS_ON_OFF, wasOnText } from '@/lib/relay';
  import { ACTION_LABEL, rowActions, rowNote, sentText, signInText, type RelayAction } from '@/lib/relayplugin';
  import { app } from '@/lib/stores/app.svelte';
  import { relay } from '@/lib/stores/relay.svelte';

  let { stamp, hidden, busy }: { stamp: string; hidden: boolean; busy: boolean } = $props();

  $effect(() => {
    void stamp;
    untrack(() => void relay.load(true));
  });

  const st = $derived(relay.status);
  const waiting = $derived(relay.signingIn || !!st?.sign_in.in_progress);
  const actions = $derived(st ? rowActions(st, waiting) : []);
  const note = $derived(st ? rowNote(st, hidden) : null);
  const wasOn = $derived(wasOnText(st));
  const PRIMARY: ReadonlySet<RelayAction> = new Set<RelayAction>(['set_up', 'start', 'sign_in']);

  // A click can take its own button away (Stop becomes Start): keep the keyboard in the row.
  let buttons = $state<HTMLElement | null>(null);
  let acted = false;
  const shown = $derived(`${actions.join()} ${!!wasOn}`);
  $effect(() => {
    void shown;
    if (!acted || busy || relay.busy) return;
    acted = false;
    void tick().then(() => {
      if (document.activeElement === document.body) buttons?.querySelector<HTMLElement>('button:not([disabled])')?.focus();
    });
  });

  const run: Record<RelayAction, () => void> = {
    set_up: () => relay.openWizard('missing'),
    start: () => void relay.askStart(),
    stop: () => void relay.setSharing(false),
    retry: () => void relay.retry(),
    sign_in: () => void relay.signIn(),
    cancel_sign_in: () => void relay.cancelSignIn(),
    change_address: () => relay.openWizard('relay'),
    choose_data: () => relay.openWizard('groups'),
    check_room: () => relay.openWizard('room'),
    sign_out: () => void relay.signOut(),
  };
</script>

{#if st?.available && !st.plugin}
  {#if wasOn}<p class="text-[12px]" role="status" data-relay-was-on>{WAS_ON_OFF(st.host)}</p>{/if}
{:else if st?.plugin}
  <div class="grid gap-1.5 text-[12px] [overflow-wrap:anywhere]" data-relay-row data-relay-controls>
    <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5">
      <dt class="text-muted-foreground">Relay address</dt>
      <dd class="mono">{st.origin ?? 'Not set'}</dd>
      <dt class="text-muted-foreground">Signed in</dt>
      <dd>{signInText(st, waiting)}</dd>
      <dt class="text-muted-foreground">Data to send</dt>
      <dd>{sentText(st) ?? 'Nothing chosen'}</dd>
    </dl>
    {#if wasOn}
      <div class="border-warning/40 bg-warning/5 flex flex-wrap items-center gap-2 rounded-md border px-2.5 py-1.5" data-relay-was-on>
        <p role="status" class="min-w-0 flex-1 basis-60">{wasOn} Nothing is sent until you do.</p>
        <Button size="sm" variant="outline" class="min-h-11" disabled={busy || relay.busy} onclick={() => ((acted = true), void relay.dismissWasOn())}>Not now</Button>
      </div>
    {/if}
    {#if note}<p role="status">{note}</p>{/if}
    {#if st.sign_in.error && !waiting}<p class="text-destructive" role="alert">{sentence(st.sign_in.error)}</p>{/if}
    <div class="flex flex-wrap gap-2" bind:this={buttons}>
      {#each actions as a (a)}
        <Button size="sm" variant={PRIMARY.has(a) ? 'default' : 'outline'} class="min-h-11" disabled={busy || (relay.busy && a !== 'cancel_sign_in')} onclick={() => ((acted = true), run[a]())}>{ACTION_LABEL[a]}</Button>
      {/each}
      <Button size="sm" variant="link" class="min-h-11 px-0" onclick={() => app.go('share-relay')}>Open the Team relay page</Button>
    </div>
  </div>
{/if}
