<script lang="ts">
  /** An overlay design in a list: the page its made-up values call for, drawn small over the checkerboard, with its name and what it is. */
  import type { Snippet } from 'svelte';
  import OverlayFace from './OverlayFace.svelte';
  import './OverlayBackdrop.css';
  import { playsSound, type OverlayDesign } from '@/lib/designer/overlayDesigns';
  import { overlaySample, pageNow, sampleRules } from '@/lib/designer/overlayUse';
  import { PREVIEW_T, lookFor } from '@/lib/designer/viewer';
  import { designer } from '@/lib/designer/store.svelte';
  import type { Look } from '@/lib/designer/look';
  import type { Panel } from '@/lib/designer/panel';
  import type { MockSignalStep } from '@/lib/contract/mock-signals';

  let { design: d, about = '', sample: step = 'ship', alerts = [], panels = designer.panels, looks = designer.looks, children }: { design: OverlayDesign; about?: string; sample?: MockSignalStep; alerts?: readonly string[]; panels?: Readonly<Record<string, { panel: Panel }>>; looks?: Readonly<Record<string, Look>>; children?: Snippet } = $props();

  let near = $state(false);
  function watch(node: HTMLElement) {
    if (typeof IntersectionObserver !== 'function') {
      near = true;
      return;
    }
    const o = new IntersectionObserver((es) => {
      if (!es.some((e) => e.isIntersecting)) return;
      near = true;
      o.disconnect();
    }, { rootMargin: '300px' });
    o.observe(node);
    return { destroy: () => o.disconnect() };
  }
  let room = $state(320);
  const fit = $derived(Math.min(Math.min(320, room || 320) / d.w, 180 / d.h));
  const sample = $derived(overlaySample(step, PREVIEW_T, alerts));
  const page = $derived(pageNow(d, sampleRules(sample)));
  const parts = $derived(d.pages.reduce((n, p) => n + p.parts.length, 0));
</script>

<li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] content-start gap-2 p-2.5" use:watch data-overlay-card={d.id}>
  <div class="grid h-[180px] place-items-center" bind:clientWidth={room}>
    <div class="dz-backdrop-space overflow-hidden rounded border" style:width="{d.w * fit}px" style:height="{d.h * fit}px">
      {#if near}<OverlayFace design={d} {page} width={d.w * fit} {sample} {panels} {looks} />{/if}
    </div>
  </div>
  <div class="min-w-0">
    <h3 class="truncate text-[13.5px] font-semibold">{d.name}</h3>
    {#if about}<p class="text-[12.5px]">{about}</p>{/if}
    <p class="text-muted-foreground text-[11.5px]">{d.w} x {d.h} · {d.follow_maker ? "the ship maker's colours" : lookFor(d.look, looks).name} · {parts} {parts === 1 ? 'part' : 'parts'}{d.pages.length > 1 ? ` on ${d.pages.length} pages` : ''}{playsSound(d) ? ' · plays alert sounds' : ''}{d.crime_stat ? ' · CrimeStat shown' : ''}</p>
  </div>
  {@render children?.()}
</li>
