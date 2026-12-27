<script lang="ts">
  /**
   * The face of every control of a panel (a button, a switch, a choice, a page key): a lit tile when
   * it is on, a quiet one when it is off, an outline with a striped edge while it moves, a dashed
   * hatched one when its state is not known. Name, state word on its own line, icon as large as the
   * rest leaves, and one line for the answer or the reason. The colours are the wrapper's
   * (../controls.css `.cp-key`); state is fill against outline and a word, never colour alone.
   */
  import type { KeyFaceView } from '@/lib/designer/keys';
  import { keyFit } from '@/lib/designer/keys';
  import PanelIcon from './PanelIcon.svelte';

  let {
    face,
    sub = '',
    subTone = null,
    cool = false,
    knob = null,
    like = undefined,
    px = 15,
    wide = 1,
  }: {
    face: KeyFaceView;
    /** The answer, the reason, or what a press sends. */
    sub?: string;
    subTone?: 'ok' | 'warn' | 'danger' | null;
    /** The gate takes no second press of it yet. */
    cool?: boolean;
    /** Drawn as a switch: its knob on or off; null: an icon. */
    knob?: 'on' | 'off' | null;
    /** Sizes the label as if it were this text: keys side by side then share one size. */
    like?: string;
    px?: number;
    wide?: number;
  } = $props();
  let w = $state(0);
  let h = $state(0);
  const sized = $derived(like ?? face.label);
  const fit = $derived(keyFit({ w, h, label: sized.length, word: face.word.length, sub: sub.length, icon: !!face.icon || knob !== null, px, wide, longest: Math.max(...sized.split(' ').map((x) => x.length)) }));
</script>

<span class="cp-kf" data-stack={fit.stack || undefined} data-text={(!face.icon && knob === null && !face.word) || undefined}>
  <span class="cp-kf-in" bind:clientWidth={w} bind:clientHeight={h}>
    {#if fit.icon}
      {#if knob !== null}
        <span class="cp-knob" data-on={knob === 'on' || undefined} style:--kh="{Math.min(fit.icon, h * 0.26, w * 0.3)}px" aria-hidden="true"><span></span></span>
      {:else if face.icon}
        <span class="cp-kf-icon" style:font-size="{fit.icon}px" aria-hidden="true"><PanelIcon name={face.icon} class="cp-kf-svg" /></span>
      {/if}
    {/if}
    {#if face.label}<span class="cp-kf-label" data-two={fit.two || undefined} style:font-size="{fit.label}px">{face.label}</span>{/if}
    {#if face.word}<span class={fit.word ? 'cp-kf-word' : 'cp-sr'} style:font-size="{fit.word}px">{face.word}</span>{/if}
    {#if sub}<span class={fit.sub ? 'cp-kf-sub' : 'cp-sr'} data-sub data-sub-tone={subTone ?? undefined} style:font-size="{fit.sub}px">{sub}</span>{/if}
    {#if face.tone === 'warn' || face.tone === 'danger'}<span class="cp-sr"> ({face.tone === 'warn' ? 'caution' : 'warning'})</span>{/if}
  </span>
  {#if face.tone === 'warn' || face.tone === 'danger'}<span class="cp-kf-corner" aria-hidden="true">!</span>{/if}
  {#if cool}<svg class="cp-kf-cool" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="7.5" pathLength="100" /></svg>{/if}
</span>
