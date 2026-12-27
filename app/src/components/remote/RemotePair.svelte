<script lang="ts">
  /**
   * The paired page's first screen: pair this device with the PC (LAN view;
   * docs/plans/specs/telemetry-lan-view.md).
   *
   * 1. With the QR code's link the secret is in the page's address (`#q=`, never sent to the
   *    PC); without it the player types the 8-symbol code the PC shows.
   * 2. The page proves it knows the secret and shows a 4-digit check number. The player
   *    compares it with the number on the PC and presses Accept there.
   * 3. The PC hands over this device's key, wrapped; the page keeps it in this browser only.
   *
   * Nothing here is sent before the player presses Pair. A refusal says why, as the PC said it
   * (expired or replaced, no window, wrong code, busy, declined, too many tries, ...; see
   * lib/remote/view.ts `pairFailText`), and an exception on the page names only its kind
   * (network, or something this browser lacks): never the code.
   * - A new QR link opened in this tab while it is still open (`secret` changes without a
   *   reload): the old error goes and the new code is used.
   * - Refreshed while it waits: the started pairing is kept for this tab (`tab`, sessionStorage)
   *   and the page goes on waiting; it is dropped once the PC answered.
   */
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Link from '@lucide/svelte/icons/link';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { onDestroy, untrack } from 'svelte';
  import { PENDING_MS, checkNumber, forgetPending, loadPending, newNonce, pairKey, proof, savePending, unwrapKey, waitProof, type Paired, type PendingPair, type Via } from '@/lib/remote/protocol';
  import { PairFailure, cleanDeviceName, pairFailText, pairFailureOf, pairRefusal, type PairReason } from '@/lib/remote/view';

  /** `demo`, `demoReason`, `demoVia`: the browser mock's demo states (renders only). */
  let {
    base,
    secret,
    tab = null,
    onpaired,
    demo = null,
    demoReason = null,
    demoVia = null,
  }: { base: string; secret: string | null; /** This tab's own storage. */ tab?: Storage | null; onpaired: (p: Paired) => void; demo?: 'waiting' | 'refused' | null; demoReason?: PairReason | null; demoVia?: Via | null } = $props();

  // A plain default name: the player can change it, and the PC shows it.
  let name = $state(/iPad|Tablet/i.test(globalThis.navigator?.userAgent ?? '') ? 'Tablet' : 'Phone');
  let code = $state('');
  // The browser mock's demo states (renders only): read once.
  const shown = untrack(() => demo);
  let step = $state<'start' | 'working' | 'waiting' | 'done'>(shown === 'waiting' ? 'waiting' : 'start');
  let check = $state(shown === 'waiting' ? '0427' : '');
  let error = $state<string | null>(shown === 'refused' ? untrack(() => pairFailText(new PairFailure(demoReason ?? 'expired', { retryAfter: 42 }), demoVia ?? 'qr')) : null);
  let timer: ReturnType<typeof setTimeout> | null = null;
  let stopped = false;
  onDestroy(() => {
    stopped = true;
    if (timer) clearTimeout(timer);
  });

  const via = $derived<Via>(secret ? 'qr' : 'code');
  // A new link (a new code) arrived in this open tab: the last attempt's error no longer applies.
  let lastSecret = untrack(() => secret);
  $effect(() => {
    const s = secret;
    if (s === lastSecret) return;
    lastSecret = s;
    untrack(() => {
      if (step === 'start') error = null;
    });
  });
  // As the PC stores it (format characters such as emoji joiners dropped): a name the PC would
  // change is refused there as a malformed request.
  const cleanName = $derived(cleanDeviceName(name));

  async function post(path: string, body: unknown): Promise<Response> {
    return fetch(`${base}${path}`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  }

  async function pair(e: SubmitEvent) {
    e.preventDefault();
    error = null;
    const typed = via === 'qr' ? (secret ?? '') : code;
    const p = pairKey(via, typed);
    if (!p) {
      error = 'That is not a pairing code: 8 letters and digits, as the PC shows them.';
      return;
    }
    if (!cleanName) {
      error = 'Give this device a name.';
      return;
    }
    step = 'working';
    const nonce = newNonce();
    try {
      const r = await post('/api/pair', { nonce, name: cleanName, via, proof: proof(p, nonce, cleanName) });
      if (!r.ok) throw await pairRefusal(r);
      const v = (await r.json()) as { request: string; server_nonce: string };
      const pending: PendingPair = { via, code: typed, nonce, name: cleanName, request: v.request, server_nonce: v.server_nonce, at: Date.now() };
      savePending(tab, pending);
      wait(p, pending, 1000);
    } catch (err) {
      fail(err, via);
    }
  }

  /** Shows the check number and asks the PC every second until it answered. */
  function wait(p: Uint8Array, v: PendingPair, first: number) {
    check = checkNumber(p, v.nonce, v.server_nonce);
    step = 'waiting';
    const poll = async () => {
      if (stopped) return;
      try {
        const w = await post('/api/pair/wait', { request: v.request, proof: waitProof(p, v.request) });
        if (!w.ok) throw await pairRefusal(w);
        const s = (await w.json()) as { state: string; device?: string; wrap?: string; tag?: string };
        if (stopped) return;
        if (s.state === 'waiting') {
          timer = setTimeout(() => void poll(), 1000);
          return;
        }
        const kd = s.state === 'accepted' && s.device && s.wrap && s.tag ? unwrapKey(p, v.nonce, v.server_nonce, s.device, s.wrap, s.tag) : null;
        if (s.state === 'declined') throw new PairFailure('declined');
        // An answer whose key does not check out: not from the PC this code came from.
        if (!kd || !s.device) throw new PairFailure('bad_code');
        step = 'done';
        onpaired({ device: s.device, key: Array.from(kd, (b) => b.toString(16).padStart(2, '0')).join('') });
      } catch (err) {
        if (stopped) return;
        // The network blinked (the phone slept, the page is being left): the PC still asks.
        if (pairFailureOf(err).reason === 'network' && Date.now() - v.at < PENDING_MS) {
          timer = setTimeout(() => void poll(), 2000);
          return;
        }
        fail(err, v.via);
      }
    };
    timer = setTimeout(() => void poll(), first);
  }

  function fail(err: unknown, how: Via) {
    const f = pairFailureOf(err);
    // The PC said no: the kept code is not offered again after a refresh.
    if (f.reason !== 'network') forgetPending(tab);
    step = 'start';
    error = pairFailText(f, how);
  }

  // The page was refreshed while the PC asked: go on waiting for its answer. A new link wins.
  untrack(() => {
    const v = shown ? null : loadPending(tab, Date.now());
    const p = v && (!secret || v.code === secret) ? pairKey(v.via, v.code) : null;
    if (!v || !p) return;
    name = v.name;
    wait(p, v, 0);
  });
</script>

<main class="grid min-h-full place-items-center p-4">
  <div class="bg-card grid w-full max-w-[28rem] gap-4 rounded-xl border p-5">
    <div class="flex items-center gap-2">
      <Link class="text-primary size-6" aria-hidden="true" />
      <h1 class="text-[20px] font-semibold">Pair with your PC</h1>
    </div>
    {#if step === 'waiting'}
      <p class="text-[16px]">Check that your PC shows this number, then press <strong>Accept</strong> there.</p>
      <p class="font-display text-center text-[44px] font-semibold tracking-[0.3em]" aria-label="Check number {check.split('').join(' ')}">{check}</p>
      <p class="text-muted-foreground inline-flex items-center gap-2 text-[14px]" role="status"><LoaderCircle class="size-4 shrink-0 motion-safe:animate-spin" aria-hidden="true" />Waiting for the PC…</p>
    {:else}
      <p class="text-muted-foreground text-[15px]">
        This page shows Live telemetry from StarOrg Codex on your PC. It works on your home network only, and only after you accept this device on the PC.
      </p>
      <form class="grid gap-3" onsubmit={pair}>
        <label class="grid gap-1 text-[15px]">
          <span class="font-medium">Name of this device</span>
          <input class="bg-background focus-visible:ring-ring/60 h-11 rounded-lg border px-3 text-[16px] outline-none focus-visible:ring-2" bind:value={name} maxlength="32" autocomplete="off" />
        </label>
        {#if via === 'code'}
          <label class="grid gap-1 text-[15px]">
            <span class="font-medium">Pairing code from the PC</span>
            <input class="bg-background focus-visible:ring-ring/60 h-11 rounded-lg border px-3 font-mono text-[18px] tracking-widest uppercase outline-none focus-visible:ring-2" bind:value={code} placeholder="XXXX-XXXX" maxlength="9" autocomplete="off" autocapitalize="characters" spellcheck="false" />
          </label>
        {:else}
          <p class="text-[15px]">The code came with the link you opened.</p>
        {/if}
        <!-- An icon with the words: never colour alone. -->
        {#if error}<p class="text-destructive flex items-start gap-2 text-[15px]" role="alert"><CircleAlert class="mt-0.5 size-[1.1em] shrink-0" aria-hidden="true" /><span>{error}</span></p>{/if}
        <button type="submit" class="press bg-primary text-primary-foreground focus-visible:ring-ring/60 focus-visible:ring-offset-card h-11 rounded-lg px-4 text-[16px] font-medium outline-none focus-visible:ring-2 focus-visible:ring-offset-2 disabled:opacity-60" disabled={step === 'working'}>
          {step === 'working' ? 'Pairing…' : 'Pair'}
        </button>
      </form>
      <p class="text-muted-foreground text-[13px]">
        Scanning the QR code on the PC is safer than typing the code. The connection to your PC is not encrypted. Every request is signed, so nobody else on the network can use it, but they could see the values on the way.
      </p>
    {/if}
    <p class="text-muted-foreground text-[12px]">StarOrg Codex is an unofficial Star Citizen fan project, not affiliated with the Cloud Imperium group of companies.</p>
  </div>
</main>
