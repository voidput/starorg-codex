<script lang="ts">
  /**
   * The one confirmation dialog of a window's game presses (lib/stores/controls.svelte.ts):
   * dangerous actions ask here every time, from the Actions tab, the display's Actions page and
   * the quick bar alike (`dangerConfirm`), and the helmet where there is no air (`air`,
   * lib/cockpit/helmetAir.ts). Mounted once by the window's root; on a paired device only for that
   * last one, a question of the page (its dangerous actions are pressed on the PC only, and it
   * never sends a confirmation). Focus goes back to
   * the button that asked when the dialog leaves it nowhere.
   */
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import { dangerConfirm } from '@/lib/telemetry';
  import { controls } from '@/lib/stores/controls.svelte';

  const p = $derived(controls.confirm);
  const ask = $derived(p?.dangerous ? dangerConfirm(p.action, p.hold) : p?.air ? { ...p.air, confirmLabel: 'Press anyway' } : null);

  $effect(() => {
    if (controls.confirmOpen) return;
    controls.confirm = null;
    const b = controls.opener;
    if (b && b.isConnected && (document.activeElement === null || document.activeElement === document.body)) b.focus();
  });
</script>

<ActionDialog
  bind:open={controls.confirmOpen}
  title={ask?.title ?? 'Press game inputs from the app?'}
  description={ask?.description ?? `This presses ${controls.confirmName()} in your game now, as if you pressed the key.`}
  confirmLabel={ask?.confirmLabel ?? (p?.hold ? `Hold ${p.hold} ms` : 'Press')}
  busyLabel="Pressing…"
  destructive={!!p?.dangerous || !!p?.air}
  onconfirm={() => controls.confirmed()}
/>
