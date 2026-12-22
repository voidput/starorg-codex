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
   *   here; removing the device on the PC ends it there, and the page says so ("Removed on
   *   the PC") with a way back to pairing.
   * - The PC dropped away: a banner says the page is trying again and the bar's link badge
   *   reads "Reconnecting", so the last frame is not taken for live data.
   * - Demo (`?backend=mock` only): `&link=lost` shows the banner, `&link=removed` the removed
   *   screen, `&pair=refused&reason=<reason>&via=qr|code` a pairing refusal's sentence, and
   *   `&note=no_line|start_failed` the PC's reason for not streaming (lib/contract/mock.ts).
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import DisplayShell, { type ShellBar } from '@/components/telemetry/display/DisplayShell.svelte';
  import RemoteBar from '@/components/remote/RemoteBar.svelte';
  import RemotePair from '@/components/remote/RemotePair.svelte';
  import { setTransport } from '@/lib/contract/client';
  import { DISPLAY_PAGE_KEY, parsePage, type DisplayPage } from '@/lib/display';
  import { forgetPaired, loadPaired, savePaired, secretFromHash, type Paired } from '@/lib/remote/protocol';
  import { createRemoteTransport, unpairedTransport } from '@/lib/remote/transport';
  import { lanNoteOf, remoteHero } from '@/lib/remote/view';
  import { telemetry } from '@/lib/stores/telemetry.svelte';

  telemetry.quietAlerts = true;

  const params = new URLSearchParams(window.location.search);
  const mock = params.get('backend') === 'mock';
  const demoPair = mock ? params.get('pair') : null;
  const demoLink = mock ? params.get('link') : null;
  // `&pair=refused&reason=locked&via=code`: a refusal's sentence (renders only).
  const demoReason = mock ? (params.get('reason') as import('@/lib/remote/view').PairReason | null) : null;
  const demoVia = mock ? (params.get('via') === 'code' ? 'code' : params.get('via') === 'qr' ? 'qr' : null) : null;
  const base = window.location.origin;
  const storage = (() => {
    try {
      return window.localStorage;
    } catch {
      return null;
    }
  })();

  // The QR's secret: read at load, then taken out of the address bar (and so out of history).
  // A QR link opened again while this tab is open (a new code from the PC) reaches it as a
  // fragment change, without a reload: read it then too, or the page pairs with the old code.
  const firstSecret = secretFromHash(window.location.hash);
  let secret = $state(firstSecret);
  if (firstSecret) history.replaceState(null, '', window.location.pathname + window.location.search);
  function onHash() {
    const s = secretFromHash(window.location.hash);
    if (!s) return;
    history.replaceState(null, '', window.location.pathname + window.location.search);
    secret = s;
  }

  let paired = $state<Paired | null>(mock ? (demoPair ? null : { device: '0011223344556677', key: '00'.repeat(32) }) : loadPaired(storage));
  let ready = $state(false);
  // The event stream dropped and is being tried again.
  let lost = $state(demoLink === 'lost');
  // The PC no longer knows this device (removed there): the key is forgotten already.
  let removed = $state(demoLink === 'removed');
  const onLink = (up: boolean) => (lost = !up);
  // Before anything can call: the PC's transport, or one that calls nothing (never the mock
  // the client would pick outside the app window).
  if (!mock) {
    const p = untrack(() => paired);
    setTransport(p ? createRemoteTransport({ base, paired: p, onUnpaired: onRemoved, onLink }) : unpairedTransport());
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
      setTransport(createRemoteTransport({ base, paired: p, onUnpaired: onRemoved, onLink }));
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

  /** The PC answered the session open with 401: forget the key now, say why, then pair. */
  function onRemoved() {
    forgetPaired(storage);
    removed = true;
  }

  /** No context menu on a long press: nothing here offers one. */
  const noMenu = (e: Event) => e.preventDefault();
  onMount(() => {
    window.addEventListener('hashchange', onHash);
    if (paired) void connect(paired);
    document.addEventListener('contextmenu', noMenu);
  });
  onDestroy(() => {
    if (typeof document !== 'undefined') document.removeEventListener('contextmenu', noMenu);
    if (typeof window !== 'undefined') window.removeEventListener('hashchange', onHash);
  });
</script>

{#snippet bar(b: ShellBar)}
  <RemoteBar {page} bar={lost ? { ...b, link: { tone: 'warning', label: 'Reconnecting' } } : b} onpage={selectPage} onunpair={unpair} />
  {#if lost}
    <p class="bg-warning/15 text-foreground border-warning/40 border-b px-4 py-2 text-[14px]" role="status">Lost the connection to your PC. Trying again… What is shown is from before.</p>
  {/if}
{/snippet}

<div class="remote-root bg-background text-foreground h-full">
  {#if removed}
    <div class="grid h-full place-items-center p-4">
      <div class="grid max-w-[44ch] justify-items-center gap-3 text-center" role="alert">
        <h1 class="text-[20px] font-semibold">Removed on the PC</h1>
        <p class="text-muted-foreground text-[15px]">Your PC no longer knows this device. Pair it again to keep watching.</p>
        <button type="button" class="bg-primary text-primary-foreground focus-visible:ring-ring/60 inline-flex h-11 items-center rounded-lg px-5 text-[15px] font-medium outline-none focus-visible:ring-2" onclick={unpair}>Pair again</button>
      </div>
    </div>
  {:else if !paired}
    <RemotePair {base} {secret} onpaired={onPaired} demo={demoPair === 'waiting' ? 'waiting' : demoPair === 'refused' ? 'refused' : null} {demoReason} {demoVia} />
  {:else if ready}
    <DisplayShell {page} onpage={selectPage} {bar} canStart={false} hero={(h) => remoteHero(h, lanNoteOf(telemetry.status))} where="on the PC" />
  {:else}
    <p class="text-muted-foreground p-4 text-[15px]" role="status">Connecting to your PC…</p>
  {/if}
</div>

<style>
  .remote-root {
    padding-bottom: env(safe-area-inset-bottom);
  }
</style>
