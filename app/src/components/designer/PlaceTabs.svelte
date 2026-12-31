<script lang="ts">
  /**
   * The strip of tabs over a place that holds several panels (lib/designer/placeTabs.ts): 44 px
   * high where it is touched. The open tab has a bar under it and heavier type, not only a colour.
   * A tab that is not open and shows a caution or a warning gets a "!"; it never opens by itself.
   */
  import type { Snippet } from 'svelte';
  import type { Look } from '@/lib/designer/look';
  import type { Panel } from '@/lib/designer/panel';
  import type { InputKind } from '@/lib/designer/shapes';
  import { TAB_STRIP_PX, tabAlarm, type Alarm } from '@/lib/designer/placeTabs';
  import { withPcHidden } from '@/lib/designer/pcValues';
  import { seatNow } from '@/lib/designer/seat';
  import type { FollowPage } from '@/lib/followPage';
  import { signals } from '@/lib/stores/signals.svelte';

  let { refs, open, look, input, panelOf, missing, live, hidePc = false, context = null, onopen, children }: {
    refs: readonly string[];
    open: string;
    look: Look;
    input: InputKind;
    panelOf: (ref: string) => Panel | null;
    /** What to call a panel that is not there. */
    missing: (ref: string) => string;
    /** Drawn with the live values; else a preview: no marks, and nothing opens. */
    live: boolean;
    /** This window hides place, destination and climb height. */
    hidePc?: boolean;
    /** What the player does: a panel that is not for it now gets no mark. */
    context?: FollowPage | null;
    onopen?: (ref: string) => void;
    children: Snippet;
  } = $props();

  const uid = $props.id();
  let strip = $state<HTMLDivElement | null>(null);
  const nameOf = (ref: string) => {
    const p = panelOf(ref);
    return p ? (p.title ?? p.name) : missing(ref);
  };
  const values = $derived(!live || signals.stale ? null : hidePc ? withPcHidden(signals.live) : signals.live);
  const alarmOf = (ref: string): Alarm | null => {
    const p = values && ref !== open ? panelOf(ref) : null;
    return p ? tabAlarm(p, values, signals.liveRule, context, seatNow(values)) : null;
  };
  function key(e: KeyboardEvent) {
    const i = refs.indexOf(open);
    const to = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? refs.length - 1 : null;
    if (to === null) return;
    e.preventDefault();
    e.stopPropagation();
    const at = Math.max(0, Math.min(refs.length - 1, to));
    onopen?.(refs[at]!);
    strip?.querySelectorAll<HTMLButtonElement>('[role=tab]')[at]?.focus();
  }
</script>

<div class="dz-tabbed">
  <!-- A drag along the strip scrolls it; it does not turn the page. -->
  <div bind:this={strip} role="tablist" tabindex="-1" aria-label="Panels in this place" class="dz-tabs" style:height="{input === 'touch' ? TAB_STRIP_PX.touch : TAB_STRIP_PX.pointer}px" style:background={look.colour.surface.slice(0, 7)} style:border-color={look.colour.edge} onkeydown={key} onpointerdown={(e) => e.stopPropagation()}>
    {#each refs as ref, i (ref)}
      {@const on = ref === open}
      {@const alarm = alarmOf(ref)}
      <button
        type="button"
        role="tab"
        id="{uid}-t{i}"
        aria-selected={on}
        aria-controls="{uid}-p"
        tabindex={on ? 0 : -1}
        title={nameOf(ref)}
        class="dz-tab outline-none focus-visible:ring-2 focus-visible:ring-inset"
        style:color={on ? look.colour.text : look.colour.muted}
        style:border-color={on ? look.colour.accent : 'transparent'}
        style:--tw-ring-color={look.colour.accent}
        data-open={on || undefined}
        data-alarm={alarm ?? undefined}
        onclick={() => onopen?.(ref)}
      >
        <span class="truncate">{nameOf(ref)}</span>
        {#if alarm}<span class="dz-tab-mark" style:color={look.colour[alarm]} style:border-color={look.colour[alarm]}><span aria-hidden="true">!</span><span class="sr-only">{alarm === 'danger' ? ', warning' : ', caution'}</span></span>{/if}
      </button>
    {/each}
  </div>
  <div id="{uid}-p" role="tabpanel" aria-labelledby="{uid}-t{Math.max(0, refs.indexOf(open))}" class="dz-tabbed-body">{@render children()}</div>
</div>
