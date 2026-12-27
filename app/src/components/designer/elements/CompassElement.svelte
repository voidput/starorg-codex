<script lang="ts">
  /** `compass`: the heading on a ring that turns under a fixed mark at the top. */
  import type { CompassEl } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { isMissing, readingText, type Reading } from '@/lib/designer/values';
  import { polar } from '@/lib/overlay/graphic';
  import { Turn } from '@/lib/designer/glide';
  import { inUtc } from '@/lib/designer/zone';
  import MissingFace from './MissingFace.svelte';

  let { r, def, wrong = false }: { el: CompassEl; r: Reading; def: SignalDef | undefined; wrong?: boolean } = $props();
  const utc = inUtc();
  const v = $derived(r.t === 'number' && !wrong ? r.v : null);
  /** The ring's angle the short way round from the last one: through north it turns on, not back. */
  const turns = new Turn();
  const turn = $derived(turns.of(v));
  const CARD = [
    { deg: 0, label: 'N' },
    { deg: 90, label: 'E' },
    { deg: 180, label: 'S' },
    { deg: 270, label: 'W' },
  ];
  /** Static: the ring turns as a whole (customPanel.css `.cp-compass-ring`); its letters turn back, so they stay upright. */
  const TICKS = Array.from({ length: 36 }, (_, i) => i * 10).map((d) => ({ d, a: polar(50, 50, 40, d), b: polar(50, 50, d % 90 === 0 ? 32 : 36, d) }));
  const CARDS = CARD.map((c) => ({ ...c, p: polar(50, 50, 25, c.deg) }));
</script>

<div class="cp-compass">
  {#if wrong || isMissing(r) || v === null || turn === null}
    <span class="cp-outline cp-compass"><svg viewBox="0 0 100 100" aria-hidden="true"><circle class="cp-gauge-track" cx="50" cy="50" r="40" />{#each TICKS as t (t.d)}<line class="cp-tick" x1={t.a[0]} y1={t.a[1]} x2={t.b[0]} y2={t.b[1]} />{/each}</svg>
    <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} /></span>
  {:else}
    <svg viewBox="0 0 100 100" aria-hidden="true">
      <circle class="cp-gauge-face" cx="50" cy="50" r="44" />
      <circle class="cp-gauge-track" cx="50" cy="50" r="40" />
      <!-- The lubber line: the fixed mark at the top runs down to the heading's frame, under the turning card. -->
      <line class="cp-compass-lubber" x1="50" y1="12" x2="50" y2="36" />
      <g class="cp-compass-ring" data-glide={turn.glide} style:transform="rotate({(-turn.deg).toFixed(1)}deg)">
        {#each TICKS as t (t.d)}
          <line class="cp-tick" x1={t.a[0]} y1={t.a[1]} x2={t.b[0]} y2={t.b[1]} />
        {/each}
        {#each CARDS as c (c.label)}
          <text class="cp-compass-card" x={c.p[0]} y={c.p[1]} text-anchor="middle" dominant-baseline="central" style:transform="rotate({turn.deg.toFixed(1)}deg)">{c.label}</text>
        {/each}
      </g>
      <path class="cp-mark-fill" d="M50 4 L46 12 L54 12 Z" />
    </svg>
    <span class="cp-value cp-compass-value" data-framed>{readingText(r, def, { utc })}</span>
  {/if}
</div>
