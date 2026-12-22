<script lang="ts">
  /**
   * The cockpit's ship model (docs/plans/specs/cockpit-ship-model.md): the current ship's Print
   * shell in 3D, at the lightest detail the Explorer's Model tab offers. Loaded by
   * `ShipModelCard` only while the card is open, and keyed on the ship, so closing the card or
   * changing ship unmounts it and disposes the scene (and stops an export still running).
   *
   * A cached model shows at once; one that needs an export waits for "Load" (it runs in its own
   * process, under the memory limit). The view turns slowly while it is on screen and the page is
   * visible, never with `prefers-reduced-motion`; the pixel ratio is capped.
   */
  import { onDestroy, onMount } from 'svelte';
  import Box from '@lucide/svelte/icons/box';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import { Button } from '@/components/ui/button';
  import { assetApi, PERSONAL_USE } from '@/lib/contract/assets';
  import { api, toContractError } from '@/lib/contract/client';
  import type { ChannelRef } from '@/lib/contract/types';
  import { gbText } from '@/lib/memory';
  import { fetchGlb, FetchCancelled, sizeText, trianglesText, webglAvailable, webglProblem } from '@/lib/modelview';
  import { ModelScene, parseGlb, type ModelStats } from '@/lib/modelscene';
  import { cappedPixelRatio, exportGuard, shipModelFailure, shipModelPlan, shipModelProblem, shouldSpin, startSpin, type ShipModelPlan } from '@/lib/shipmodel';

  let { target, what, name }: { target: ChannelRef; what: string; name: string } = $props();

  type Phase = 'info' | 'idle' | 'exporting' | 'loading' | 'building' | 'ready';
  let phase = $state<Phase>('info');
  let plan = $state<ShipModelPlan | null>(null);
  let problem = $state<string | null>(webglAvailable() ? null : webglProblem(new Error('no WebGL context on a test canvas')));
  let memAsk = $state<string | null>(null);
  let stats = $state<ModelStats | null>(null);
  let host = $state<HTMLDivElement | null>(null);
  let scene: ModelScene | null = null;
  let alive = true;
  /** The export the current "Load" started: cancelled when the view goes away, even if reported late. */
  let guard: ReturnType<typeof exportGuard> | null = null;
  const cancelJob = (job: string) => void api.cancelJob(job).catch(() => {});

  // Auto-rotate inputs.
  const motionQuery = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;
  let reduced = $state(motionQuery?.matches ?? false);
  let pageVisible = $state(typeof document === 'undefined' || document.visibilityState !== 'hidden');
  let onScreen = $state(true);
  let rotateOff = $state(false);
  let dragging = $state(false);
  const spinning = $derived(shouldSpin({ shown: phase === 'ready' && !!stats, reduced, pageVisible, onScreen, paused: rotateOff || dragging }));

  const theme = (): 'dark' | 'light' => (document.documentElement.dataset.theme === 'light' ? 'light' : 'dark');

  onMount(() => {
    const onMotion = (e: MediaQueryListEvent) => (reduced = e.matches);
    motionQuery?.addEventListener('change', onMotion);
    const onVis = () => (pageVisible = document.visibilityState !== 'hidden');
    document.addEventListener('visibilitychange', onVis);
    const io = typeof IntersectionObserver === 'function' && host ? new IntersectionObserver((es) => (onScreen = es.some((e) => e.isIntersecting))) : null;
    if (io && host) io.observe(host);
    const mo = new MutationObserver(() => scene?.setTheme(theme()));
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    // Dragging the view holds the rotation until the pointer is released.
    const grab = () => (dragging = true);
    const drop = () => (dragging = false);
    host?.addEventListener('pointerdown', grab);
    window.addEventListener('pointerup', drop);
    window.addEventListener('pointercancel', drop);
    void readInfo();
    return () => {
      host?.removeEventListener('pointerdown', grab);
      window.removeEventListener('pointerup', drop);
      window.removeEventListener('pointercancel', drop);
      motionQuery?.removeEventListener('change', onMotion);
      document.removeEventListener('visibilitychange', onVis);
      io?.disconnect();
      mo.disconnect();
    };
  });

  onDestroy(() => {
    alive = false;
    guard?.close();
    scene?.dispose();
    scene = null;
  });

  // The rotation loop runs only while `spinning`; nothing is drawn otherwise (the scene draws on change).
  $effect(() => {
    if (!spinning) return;
    return startSpin((a) => scene?.spin(a), requestAnimationFrame, cancelAnimationFrame, performance.now());
  });

  async function readInfo() {
    if (problem) {
      phase = 'idle';
      return;
    }
    phase = 'info';
    try {
      const i = await assetApi.modelInfo({ target: $state.snapshot(target), what, name });
      if (!alive) return;
      plan = shipModelPlan(i);
      phase = 'idle';
      if (plan.kind === 'show') void load(false);
    } catch (e) {
      if (!alive) return;
      const err = toContractError(e);
      problem = shipModelProblem(err.code, err.message);
      phase = 'idle';
    }
  }

  function ensureScene(): ModelScene | null {
    if (scene) return scene;
    if (!host) return null;
    try {
      scene = new ModelScene(host, theme(), cappedPixelRatio(window.devicePixelRatio));
      scene.onContextLost = () => {
        problem = 'The 3D view lost its graphics context (a driver reset, or the GPU was needed elsewhere). Close and open the card to load it again.';
        stats = null;
        phase = 'idle';
        scene?.dispose();
        scene = null;
      };
      return scene;
    } catch (e) {
      problem = webglProblem(e);
      return null;
    }
  }

  async function load(force: boolean) {
    if (!plan || plan.kind === 'none') return;
    const lod = plan.lod;
    const cached = plan.kind === 'show';
    memAsk = null;
    phase = cached ? 'loading' : 'exporting';
    const g = (guard = exportGuard(cancelJob));
    let unlisten: (() => void) | null = null;
    try {
      if (!cached) unlisten = await api.onJob((p) => g.seen(p));
      // Closed or a new ship while the listener was set up: start nothing.
      if (!alive) return;
      const v = await assetApi.modelView({ target: $state.snapshot(target), what, name, lod, force });
      if (!alive) return;
      phase = 'loading';
      const data = await fetchGlb(v, $state.snapshot(target), assetApi.modelChunk, () => {}, () => !alive);
      if (!alive) return;
      phase = 'building';
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      const root = await parseGlb(data);
      if (!alive) return;
      const sc = ensureScene();
      if (!sc) {
        phase = 'idle';
        return;
      }
      stats = sc.show(root);
      phase = 'ready';
    } catch (e) {
      if (!alive || e instanceof FetchCancelled) return;
      phase = 'idle';
      const err = toContractError(e);
      const f = shipModelFailure(err.code, err.message);
      if (f.kind === 'ask') memAsk = f.text;
      else if (f.kind === 'problem') problem = f.text;
    } finally {
      unlisten?.();
      g.done();
    }
  }
</script>

<div class="grid gap-2" data-ship-model data-phase={phase}>
  <div class="relative h-[260px] overflow-hidden rounded-md border bg-[radial-gradient(ellipse_at_center,var(--color-muted)_0%,transparent_75%)] @min-[860px]/tele:h-[320px]">
    <div bind:this={host} class="absolute inset-0" role={stats ? 'img' : undefined} aria-label={stats ? `3D model of ${name}` : undefined} title={stats ? 'Drag to orbit, scroll to zoom' : undefined}></div>
    {#if stats}
      <div class="absolute top-2 right-2 flex gap-1">
        {#if !reduced}
          <Button variant={rotateOff ? 'outline' : 'default'} size="xs" aria-pressed={!rotateOff} title="Turn the model slowly" onclick={() => (rotateOff = !rotateOff)} data-ship-model-rotate><RefreshCw aria-hidden="true" />Rotate</Button>
        {/if}
        <Button variant="outline" size="xs" aria-label="Reset view" title="Reset view" onclick={() => scene?.resetView()}><RotateCcw aria-hidden="true" /></Button>
      </div>
    {/if}
    {#if phase !== 'ready' || problem}
      <div class="absolute inset-0 grid place-items-center p-3">
        <div class="bg-card/90 grid max-w-sm gap-2 rounded-md border p-3 text-[12.5px]">
          {#if problem}
            <p class="text-muted-foreground" data-ship-model-problem>{problem}</p>
          {:else if memAsk}
            <p>{memAsk}</p>
            <div><Button size="xs" onclick={() => void load(true)}><Box aria-hidden="true" />Load anyway</Button></div>
          {:else if phase === 'info'}
            <p class="text-muted-foreground flex items-center gap-2"><LoaderCircle class="size-4 shrink-0 animate-spin motion-reduce:animate-none" aria-hidden="true" />Looking up the model…</p>
          {:else if phase === 'exporting'}
            <p class="flex items-center gap-2"><LoaderCircle class="size-4 shrink-0 animate-spin motion-reduce:animate-none" aria-hidden="true" />Exporting the model in its own process…</p>
          {:else if phase === 'loading' || phase === 'building'}
            <p class="flex items-center gap-2"><LoaderCircle class="size-4 shrink-0 animate-spin motion-reduce:animate-none" aria-hidden="true" />{phase === 'loading' ? 'Reading the model…' : 'Building the 3D view…'}</p>
          {:else if plan?.kind === 'load'}
            <p>Not exported yet. Loading exports it once, in its own process (about {gbText(plan.step.need)} of memory for a moment); after that it shows from the cache.</p>
            {#if plan.ask}<p class="text-warning text-[12px]">Not much memory is free now (is the game running?).</p>{/if}
            <div><Button size="xs" onclick={() => void load(false)} data-ship-model-load><Box aria-hidden="true" />Load model</Button></div>
          {:else if plan?.kind === 'none'}
            <p class="text-muted-foreground">{plan.why === 'too-big' ? 'This model is too large for the viewer.' : plan.why === 'refused' ? `Exporting it needs about ${gbText(plan.step?.need ?? 0)}, more than the memory limit allows.` : 'No model for this ship.'}</p>
          {/if}
        </div>
      </div>
    {/if}
  </div>
  <p class="text-muted-foreground flex flex-wrap gap-x-3 gap-y-0.5 text-[11.5px]">
    {#if stats}
      <span><span class="mono">{sizeText(stats.size)}</span> (W × H × L)</span>
      <span class="mono">{trianglesText(stats.triangles)}</span>
    {/if}
    <span>{PERSONAL_USE}</span>
  </p>
</div>
