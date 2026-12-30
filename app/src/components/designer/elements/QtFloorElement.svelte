<script lang="ts">
  /**
   * `qt_floor` ("Climb height"): how high to climb before quantum travel can start, as the cockpit
   * says it (lib/designer/qtFloorPart.ts, lib/cockpit/qtFloor.ts): a quiet line in SCM, in NAV the
   * climb left with a bar and why a jump cannot start, or "QT clear est.". Drawn with the heading
   * strip's words and a bar's track and fill (customPanel.css): the fill moves by transform with the
   * look's motion, and stands still without it. A tone always comes with its words.
   */
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { textWidth } from '@/lib/designer/fit';
  import { qtFloorPart, spokenQtFloor } from '@/lib/designer/qtFloorPart';
  import { Glide } from '@/lib/designer/glide';
  import MissingFace from './MissingFace.svelte';

  let { values, labelPx = 14, valuePx = 18, wide = 1 }: { values: TelemetrySignals | null; labelPx?: number; valuePx?: number; wide?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const v = $derived(qtFloorPart(values));
  const slides = new Glide();
  const glide = $derived(slides.of(0, v.t === 'view' ? v.fill : null));
  const tone = $derived(v.t !== 'view' || v.tone === null || v.tone === 'muted' ? 'none' : v.tone === 'warning' ? 'warn' : 'ok');
  const small = $derived(Math.max(11, Math.min(labelPx, h / 4)));
  const note = $derived(v.t === 'view' && v.note !== '' && h >= small * 2.6 && textWidth(v.note.length, small) * wide <= w);
  const bar = $derived(v.t === 'view' && v.fill !== null && h >= small * 3.4);
  const barH = $derived(bar ? Math.max(6, Math.min(h * 0.16, 16)) : 0);
  const head = $derived(v.t === 'view' ? Math.max(11, Math.min(valuePx * 1.6, (h - barH - (note ? small * 1.3 : 0)) * 0.7, w / wide / textWidth(v.head.length + 1, 1))) : 11);
</script>

<div class="cp-nav-strip cp-qt-floor" data-state={v.t} data-qt-tone={tone} title={v.t === 'view' && v.title ? v.title : undefined} bind:clientWidth={w} bind:clientHeight={h} style:font-size="{small}px">
  {#if v.t === 'missing'}
    <MissingFace r={v.r} />
  {:else}
    <span class="cp-sr">{spokenQtFloor(v)}</span>
    <span class="cp-nav-words" aria-hidden="true">
      <b class="cp-nav-head" data-tone={tone} style:font-size="{head}px">{v.head}</b>
      {#if note}<span class="cp-nav-note">{v.note}</span>{/if}
    </span>
    {#if bar && v.fill !== null}
      <span class="cp-track" style:width="100%" style:height="{barH}px" aria-hidden="true">
        <span class="cp-fill" data-glide={glide} style:--cp-level={v.fill.toFixed(3)}></span>
      </span>
    {/if}
  {/if}
</div>
