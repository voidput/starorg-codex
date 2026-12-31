<script lang="ts">
  /**
   * The confirm dialog for a telemetry relay join link (docs/plans/specs/telemetry-relay.md,
   * "Join link"). Mounted once in App.svelte; opened by `relay.openJoinLink` (a link pasted in
   * Settings, or one handed over by the link handler). Shows the relay's host large (the
   * punycode form the backend returns), the room and whether an invite is included. "Use this
   * relay" only fills in the address and room: it turns on neither sharing nor any data group,
   * and never signs in. When sharing is on and the link names another relay or room, it says
   * so: accepting turns sharing off until the user turns it on for the new room. Cancel has the focus when it opens. A refused link shows the reason only.
   * The app's dialog (bits-ui) traps focus and locks the page scroll while open.
   */
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { toContractError } from '@/lib/contract/client';
  import { JOIN_ONLY_FILLS, joinModel } from '@/lib/relay';
  import { linkNeeds } from '@/lib/relayslot';
  import { RELAY_PLUGIN } from '@/lib/plugins';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { relay } from '@/lib/stores/relay.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  const model = $derived(relay.join ? joinModel(relay.join.check) : null);
  /** The link is fine; the plugin it needs is not there, or may not run now. */
  const needs = $derived(linkNeeds(relay.join?.check.refused?.reason, relay.join?.check.refused?.message));
  let busy = $state(false);
  let error = $state<string | null>(null);
  let cancelRef = $state<HTMLElement | null>(null);

  const open = $derived(!!relay.join);
  $effect(() => {
    if (open) error = null;
  });

  function setOpen(v: boolean) {
    if (!v && !busy) relay.closeJoin();
  }

  function install() {
    if (relay.join) relay.keepLink(relay.join.link);
    relay.closeJoin();
    void pluginPackages.fromIndex(RELAY_PLUGIN, true);
  }

  async function accept() {
    busy = true;
    error = null;
    const paused = model?.kind === 'join' && model.turnsSharingOff;
    try {
      const s = await relay.acceptJoin();
      if (!telemetry.status) await telemetry.load();
      const teleOn = telemetry.enabled;
      const detail = paused && !s.settings.enabled
        ? 'Sharing was turned off. Nothing is sent to this room until you turn sharing on again.'
        : s.settings.enabled
          ? 'Sharing stays on for this room.'
          : teleOn
            ? 'Nothing is shared until you turn sharing on and choose what to send.'
            : 'Nothing is shared. Turn on Live telemetry to use the relay.';
      toast('success', 'Relay address and room filled in', detail);
      // The same setup as "Set up" in the Plugins list, at what is still missing. The page
      // behind it is where sharing (or, with it off, Live telemetry) is switched on.
      if (teleOn) {
        relay.panelOpen = true;
        app.go('telemetry');
      } else {
        app.settingsSection = 'telemetry';
        app.go('settings');
      }
      // Not over the next link's own question.
      if (!relay.joinWaiting) relay.openWizard('missing');
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      busy = false;
    }
  }
</script>

<Dialog.Root bind:open={() => open, setOpen}>
  <Dialog.Content
    class="sm:max-w-lg"
    showCloseButton={!busy}
    onOpenAutoFocus={(e: Event) => {
      e.preventDefault();
      cancelRef?.focus();
    }}
  >
    {#if needs}
      <Dialog.Header>
        <Dialog.Title>{needs.title}</Dialog.Title>
        <Dialog.Description>{needs.text}</Dialog.Description>
      </Dialog.Header>
      <Dialog.Footer>
        <Button variant="ghost" bind:ref={cancelRef} onclick={() => relay.closeJoin()}>{needs.install ? 'Cancel' : 'Close'}</Button>
        {#if needs.install}<Button onclick={install}>Install</Button>{/if}
      </Dialog.Footer>
    {:else if model?.kind === 'refused'}
      <Dialog.Header>
        <Dialog.Title>This link cannot be used</Dialog.Title>
        <Dialog.Description>{model.message} Nothing was changed.</Dialog.Description>
      </Dialog.Header>
      <Dialog.Footer>
        <Button variant="ghost" bind:ref={cancelRef} onclick={() => relay.closeJoin()}>Close</Button>
      </Dialog.Footer>
    {:else if model?.kind === 'join'}
      <Dialog.Header>
        <Dialog.Title>Use this relay?</Dialog.Title>
        <Dialog.Description>{model.pluginText ?? JOIN_ONLY_FILLS}</Dialog.Description>
      </Dialog.Header>
      <div class="grid gap-3 text-[12.5px]">
        <div class="grid gap-0.5 rounded-md border px-3 py-2">
          <span class="text-muted-foreground text-[12px]">Relay</span>
          <span class="mono text-lg font-semibold [overflow-wrap:anywhere]" data-relay-host>{model.host}</span>
          <span class="mono text-muted-foreground text-[12px] [overflow-wrap:anywhere]">{model.relay}</span>
        </div>
        <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
          <dt class="text-muted-foreground">Room</dt>
          <dd class="font-medium [overflow-wrap:anywhere]">{model.room}</dd>
          <dt class="text-muted-foreground">Invite</dt>
          <dd>{model.inviteText}</dd>
        </dl>
        {#if model.replaceText}<p class="text-warning" role="status">{model.replaceText}</p>{/if}
        {#if model.pauseText}<p class="text-warning" role="status" data-turns-sharing-off>{model.pauseText}</p>{/if}
        <p class="text-muted-foreground">{model.sendsText}</p>
        <p class="text-muted-foreground">Only accept links from people you trust: the relay's operator and everyone in the room can read what you send once you share.</p>
      </div>
      {#if error}<p class="text-destructive" role="alert">{error}</p>{/if}
      <Dialog.Footer>
        <Button variant="ghost" bind:ref={cancelRef} disabled={busy} onclick={() => relay.closeJoin()}>Cancel</Button>
        <Button disabled={busy} aria-busy={busy} onclick={() => void accept()}>
          {#if busy}<LoaderCircle class="animate-spin" aria-hidden="true" />Saving…{:else}Use this relay{/if}
        </Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
