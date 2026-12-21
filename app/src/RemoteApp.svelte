<script lang="ts">
  /**
   * LAN view's paired page (docs/plans/specs/telemetry-lan-view.md): the telemetry display's
   * pages on the player's own phone or tablet, read from the PC over the home network.
   *
   * - Not paired: the pairing screen (RemotePair.svelte). Paired: the display's pages
   *   (DisplayShell.svelte) through the remote transport (lib/remote/transport.ts), which
   *   calls only the read-only views the PC serves.
   * - No Start, no window controls, no settings, no alerts sound or toast here
   *   (`quietAlerts`): the PC plays them.
   * - The device's key stays in this browser's storage for this address. "Unpair" forgets it
   *   here; removing the device on the PC ends it there.
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import DisplayShell, { type ShellBar } from '@/components/telemetry/display/DisplayShell.svelte';
  import RemoteBar from '@/components/remote/RemoteBar.svelte';
  import RemotePair from '@/components/remote/RemotePair.svelte';
  import { setTransport } from '@/lib/contract/client';
  import { DISPLAY_PAGE_KEY, parsePage, type DisplayPage } from '@/lib/display';
  import { forgetPaired, loadPaired, savePaired, secretFromHash, type Paired } from '@/lib/remote/protocol';
  import { createRemoteTransport, unpairedTransport } from '@/lib/remote/transport';
  import { telemetry } from '@/lib/stores/telemetry.svelte';

  telemetry.quietAlerts = true;

  const params = new URLSearchParams(window.location.search);
  const mock = params.get('backend') === 'mock';
  const demoPair = mock ? params.get('pair') : null;
  const base = window.location.origin;
  const storage = (() => {
    try {
      return window.localStorage;
    } catch {
      return null;
    }
  })();

  // The QR's secret: read once, then taken out of the address bar (and so out of history).
  const secret = secretFromHash(window.location.hash);
  if (secret) history.replaceState(null, '', window.location.pathname + window.location.search);

  let paired = $state<Paired | null>(mock ? (demoPair ? null : { device: '0011223344556677', key: '00'.repeat(32) }) : loadPaired(storage));
  let ready = $state(false);
  // Before anything can call: the PC's transport, or one that calls nothing (never the mock
  // the client would pick outside the app window).
  if (!mock) {
    const p = untrack(() => paired);
    setTransport(p ? createRemoteTransport({ base, paired: p, onUnpaired: unpair }) : unpairedTransport());
  }

  function readPage(): DisplayPage {
    try {
      return parsePage(storage?.getItem(DISPLAY_PAGE_KEY));
    } catch {
      return 'cockpit';
    }
  }
  let page = $state<DisplayPage>(readPage());
  function selectPage(p: DisplayPage) {
    page = p;
    try {
      storage?.setItem(DISPLAY_PAGE_KEY, p);
    } catch {
      /* remembered while open only */
    }
  }

  async function connect(p: Paired) {
    if (mock) {
      const { createMockTransport } = await import('@/lib/contract/mock');
      // The mock reads its own query (`&telemetry=missions` and the rest).
      setTransport(createMockTransport({ ready: true }));
    } else {
      setTransport(createRemoteTransport({ base, paired: p, onUnpaired: unpair }));
    }
    ready = true;
    telemetry.follow();
    void telemetry.load();
    void telemetry.loadSessions();
    void telemetry.loadUsage();
  }

  function onPaired(p: Paired) {
    savePaired(storage, p);
    paired = p;
    void connect(p);
  }

  function unpair() {
    forgetPaired(storage);
    // A fresh page: no store keeps the old device's data.
    window.location.replace(window.location.pathname);
  }

  /** No context menu on a long press: nothing here offers one. */
  const noMenu = (e: Event) => e.preventDefault();
  onMount(() => {
    if (paired) void connect(paired);
    document.addEventListener('contextmenu', noMenu);
  });
  onDestroy(() => {
    if (typeof document !== 'undefined') document.removeEventListener('contextmenu', noMenu);
  });
</script>

{#snippet bar(b: ShellBar)}
  <RemoteBar {page} bar={b} onpage={selectPage} onunpair={unpair} />
{/snippet}

<div class="remote-root bg-background text-foreground h-full">
  {#if !paired}
    <RemotePair {base} {secret} onpaired={onPaired} demo={demoPair === 'waiting' ? 'waiting' : demoPair === 'refused' ? 'refused' : null} />
  {:else if ready}
    <DisplayShell {page} onpage={selectPage} {bar} canStart={false} where="on the PC" />
  {:else}
    <p class="text-muted-foreground p-4 text-[15px]" role="status">Connecting to your PC…</p>
  {/if}
</div>

<style>
  .remote-root {
    padding-bottom: env(safe-area-inset-bottom);
  }
</style>
