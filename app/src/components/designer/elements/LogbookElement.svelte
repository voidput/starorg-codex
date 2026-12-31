<script lang="ts">
  /**
   * `logbook`: the steps of the followed contract, the open contracts, the cooldowns, the earlier
   * sessions or the totals, as a list (lib/designer/logbookPart.ts). The windows of the PC offer
   * what it reads; anywhere else it says so. Each state has a sign and a word, colour only beside them.
   */
  import type { LogbookEl } from '@/lib/designer/panel';
  import { NO_LOG_HOST, logFit, logHost, logTime, logView, sampleLog, spokenLog } from '@/lib/designer/logbookPart';
  import '../logbook.css';

  /** `sampled`: the designer's made-up data; false: none, as with no answer yet. `names`: off on a window that hides places. */
  let { el, now, sampled = undefined, names = true, px = 14, wide = 1 }: { el: LogbookEl; now: number; sampled?: boolean; names?: boolean; px?: number; wide?: number } = $props();

  let w = $state(0);
  let h = $state(0);
  const host = logHost();
  const of = $derived(el.of);
  $effect(() => {
    if (sampled === undefined) return host?.hold(of);
  });
  const at = $derived(logTime(of, now));
  const log = $derived(sampled === undefined ? (host?.read(of) ?? null) : sampled ? sampleLog(at) : null);
  const v = $derived(sampled === undefined && !host ? { t: 'words' as const, text: NO_LOG_HOST } : logView(of, log, at, names));
  const spoken = $derived(v.t === 'list' ? spokenLog(v) : null);
  const fit = $derived(v.t === 'list' && w > 0 ? logFit(v, { w, h, px, wide, max: el.rows }) : null);
</script>

<div class="cp-log" data-of={of} bind:clientWidth={w} bind:clientHeight={h}>
  {#if v.t === 'words'}
    <span class="cp-list-empty">{v.text}</span>
  {:else if fit && spoken}
    <div class="cp-sr">
      {#if spoken.title}<p>{spoken.title}</p>{/if}
      <ul>{#each spoken.rows as r, i (i)}<li>{r}</li>{/each}</ul>
    </div>
    <div class="cp-log-rows" style:font-size="{fit.px}px" style:--cols={fit.cols} style:--spread="{fit.spread}em" data-marks={v.rows.some((r) => r.mark) || undefined} aria-hidden="true">
      {#if v.title || v.sum}
        <p class="cp-log-title" style:--lines={fit.title}><span>{v.title}</span>{#if v.sum}<b>{v.sum}</b>{/if}</p>
      {/if}
      {#if fit.head && v.head}
        <div class="cp-log-head">
          {#each v.head.slice(0, fit.cols + 1) as c, i (i)}<span>{c}</span>{/each}
        </div>
      {/if}
      {#each fit.rows as r, i (i)}
        <div class="cp-log-row" data-mark={r.mark} data-tone={r.tone} style:--lines={r.lines}>
          {#if r.mark}
            <svg class="cp-log-mark" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.6">
              {#if r.mark === 'done'}<path d="M2 6.5 5 9.5 10 3" />
              {:else if r.mark === 'now'}<path d="M3 1.5 10 6 3 10.5Z" fill="currentColor" stroke="none" />
              {:else if r.mark === 'failed'}<path d="M2.5 2.5l7 7M9.5 2.5l-7 7" />
              {:else if r.mark === 'gone'}<path d="M2 6h8" />
              {:else}<circle cx="6" cy="6" r="3.8" />{/if}
            </svg>
          {/if}
          <span class="cp-log-name">{r.name}</span>
          {#each r.cells.slice(0, fit.cols) as c, j (j)}<b>{c ?? '\u2013'}</b>{/each}
        </div>
      {/each}
      {#if fit.more}<p class="cp-list-empty">{fit.more}</p>{/if}
    </div>
  {/if}
</div>
