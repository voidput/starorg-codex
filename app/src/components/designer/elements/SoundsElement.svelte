<script lang="ts">
  /**
   * How the alerts sound on this PC: On, Critical only, Off, the one in force lit. Nothing goes to
   * the game: a press changes the app's own setting (lib/designer/soundMode.ts), and what is lit is
   * what is saved, never a guess. A paired device has no such setting: it says where it is set.
   */
  import type { SoundsEl } from '@/lib/designer/panel';
  import { gridFor } from '@/lib/designer/keys';
  import { NO_SOUND_HOST, SOUND_MODES, SOUND_MODE_LABEL, SOUND_MODE_SAYS, soundHost } from '@/lib/designer/soundMode';
  import KeyFace from './KeyFace.svelte';
  import KeyStill from './KeyStill.svelte';
  import '../controls.css';

  let { el, pressable, preview = false, px = 15, wide = 1 }: { el: SoundsEl; pressable: boolean; preview?: boolean; px?: number; wide?: number } = $props();

  let w = $state(0);
  let h = $state(0);
  const host = soundHost();
  $effect(() => {
    if (!preview) host?.load();
  });
  const mode = $derived(preview ? 'on' : (host?.mode ?? null));
  const reason = $derived(preview || host ? null : NO_SOUND_HOST);
  const head = $derived(el.label && h >= 90 ? Math.min(px * 1.1, h * 0.16) : 0);
  /** All three in a line, so the order reads the same everywhere; two lines only where the words would not fit one. */
  const grid = $derived(h > w ? { cols: 1, rows: 3 } : w >= 330 ? { cols: 3, rows: 1 } : gridFor(3, w, h - head * 1.4));
  const last = $derived(3 - grid.cols * (grid.rows - 1));
  const spanOf = (i: number) => (i < grid.cols * (grid.rows - 1) ? last : grid.cols);
  /** One text size for all three. */
  const LONGEST = SOUND_MODE_LABEL.critical;
  const ICON = { on: 'volume-2', critical: 'shield-alert', off: 'volume-x' } as const;
</script>

<div class="cp-select" role="group" aria-label={el.label ?? 'Alert sounds'} bind:clientWidth={w} bind:clientHeight={h} style:grid-template-rows={head ? 'auto minmax(0, 1fr)' : 'minmax(0, 1fr)'}>
  {#if head}<span class="cp-label cp-select-head" style:font-size="{head}px" aria-hidden="true">{el.label}</span>{/if}
  <div class="cp-choices" style:--cols={grid.cols * last} style:--rows={grid.rows}>
    {#each SOUND_MODES as m, i (m)}
      {@const face = { look: mode === null ? ('plain' as const) : mode === m ? ('on' as const) : ('off' as const), tone: null, label: SOUND_MODE_LABEL[m], word: '', icon: ICON[m] }}
      <span class="cp-choice" style:grid-column="span {spanOf(i)}">
        {#if pressable && !preview && host}
          <span class="cp-key" data-page data-look={face.look}>
            <button type="button" class="cp-ab ab-btn" aria-pressed={mode === m} aria-label="{SOUND_MODE_LABEL[m]}: {SOUND_MODE_SAYS[m]}" aria-disabled={host.busy || mode === null ? 'true' : undefined} onclick={() => mode !== m && host.set(m)}>
              <KeyFace {face} like={LONGEST} {px} {wide} />
            </button>
          </span>
        {:else}
          <KeyStill {face} {reason} like={LONGEST} {px} {wide} words={mode === m ? 'chosen' : ''} />
        {/if}
      </span>
    {/each}
  </div>
</div>
