<script lang="ts">
  /**
   * The paired page's "This device" panel (LAN view; docs/plans/specs/telemetry-lan-view.md):
   * this device's name as the PC knows it, the PC it is paired with (this page's own address),
   * whether actions are allowed for it, "Sound on this device" for the alert banners (off on
   * every page load; a tap here turns it on before the first alert comes), and "Forget this
   * device", which deletes the key this browser keeps (after a confirmation). The PC still lists
   * the device until it is removed there; the page says so.
   */
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import VolumeX from '@lucide/svelte/icons/volume-x';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import type { ActionsReady } from '@/lib/remote/actions';

  let {
    name,
    pc,
    actions,
    sound,
    onsound,
    onforget,
    onclose,
  }: { name: string | null; pc: string; actions: ActionsReady | null; sound: boolean; onsound: (on: boolean) => void; onforget: () => void; onclose: () => void } = $props();

  let confirmOpen = $state(false);
  const actionsText = $derived(actions === null ? 'Not known yet' : actions === 'device_off' ? 'Off (view only)' : 'Allowed on the PC');
</script>

<section class="grid max-w-[60ch] content-start gap-4 p-4" aria-labelledby="rd-title">
  <h2 id="rd-title" class="text-[18px] font-semibold">This device</h2>
  <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-[15px]">
    <dt class="text-muted-foreground">Name on the PC</dt>
    <dd class="font-medium [overflow-wrap:anywhere]">{name ?? '…'}</dd>
    <dt class="text-muted-foreground">Paired with</dt>
    <dd class="mono [overflow-wrap:anywhere]">{pc}</dd>
    <dt class="text-muted-foreground">Game actions</dt>
    <dd>{actionsText}</dd>
  </dl>
  <p class="text-muted-foreground text-[14px]">The name and the actions switch are changed on the PC, under LAN view.</p>
  <div class="grid gap-1">
    <button type="button" class="bg-card focus-visible:ring-ring/60 inline-flex h-11 w-fit items-center gap-2 rounded-lg border px-4 text-[15px] font-medium outline-none focus-visible:ring-2" aria-pressed={sound} onclick={() => onsound(!sound)}>
      {#if sound}<Volume2 class="size-5" aria-hidden="true" /> Sound on this device: on{:else}<VolumeX class="size-5" aria-hidden="true" /> Sound on this device: off{/if}
    </button>
    <p class="text-muted-foreground text-[14px]">Alerts show as banners here. With sound on, each new alert also plays its tone on this device.</p>
  </div>
  <div class="flex flex-wrap gap-3">
    <button type="button" class="bg-card focus-visible:ring-ring/60 inline-flex h-11 items-center rounded-lg border px-4 text-[15px] font-medium outline-none focus-visible:ring-2" onclick={onclose}>Back</button>
    <button type="button" class="border-destructive/60 text-destructive focus-visible:ring-ring/60 inline-flex h-11 items-center rounded-lg border px-4 text-[15px] font-medium outline-none focus-visible:ring-2" onclick={() => (confirmOpen = true)}>Forget this device</button>
  </div>
</section>

<ActionDialog
  bind:open={confirmOpen}
  title="Forget this device?"
  description="This browser deletes its key for your PC and goes back to pairing. To take the device off the PC's list too, remove it there."
  confirmLabel="Forget"
  busyLabel="Forgetting…"
  destructive
  onconfirm={async () => onforget()}
/>
