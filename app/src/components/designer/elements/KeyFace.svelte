<script lang="ts">
  /**
   * The face of every control of a panel (a button, a switch, a choice, a page key): a lit tile when
   * it is on, a quiet one when it is off, an outline with a striped edge while it moves, a dashed
   * hatched one when its state is not known. Name, state word on its own line, icon as large as the
   * rest leaves, and one line for the answer or what a press
   * really sends. A label that says something else never stands alone (keys.ts `keyWords`). The colours are the wrapper's
   * (../controls.css `.cp-key`); state is fill against outline and a word, never colour alone.
   */
  import type { KeyFaceView } from '@/lib/designer/keys';
  import { keyWords } from '@/lib/designer/keys';
  import PanelIcon from './PanelIcon.svelte';

  let {
    face,
    press = '',
    answer = '',
    note = '',
    subTone = null,
    cool = false,
    knob = null,
    like = undefined,
    px = 15,
    wide = 1,
  }: {
    face: KeyFaceView;
    /** "Press: ..." where the label says something else than the action: always drawn, as the line or as the name (keys.ts `keyWords`). */
    press?: string;
    /** The answer to a press: takes the line for a moment. */
    answer?: string;
    /** A caution or another word, where neither of those is there. */
    note?: string;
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
  const said = $derived(keyWords({ w, h, label: face.label, word: face.word, press, answer, note, icon: !!face.icon || knob !== null, px, wide, like }));
  const fit = $derived(said.fit);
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
    {#if said.label}<span class="cp-kf-label" data-two={fit.two || undefined} data-real={said.swapped || undefined} style:font-size="{fit.label}px">{said.label}</span>{/if}
    {#if said.swapped}<span class="cp-sr"> (named {face.label})</span>{/if}
    {#if said.word}<span class={fit.word ? 'cp-kf-word' : 'cp-sr'} style:font-size="{fit.word}px">{said.word}</span>{/if}
    {#if said.sub}<span class={fit.sub ? 'cp-kf-sub' : 'cp-sr'} data-sub data-sub-tone={subTone ?? undefined} style:font-size="{fit.sub}px">{said.sub}</span>{/if}
    {#if face.tone === 'warn' || face.tone === 'danger'}<span class="cp-sr"> ({face.tone === 'warn' ? 'caution' : 'warning'})</span>{/if}
  </span>
  {#if face.tone === 'warn' || face.tone === 'danger'}<span class="cp-kf-corner" aria-hidden="true">!</span>{/if}
  {#if cool}<svg class="cp-kf-cool" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="7.5" pathLength="100" /></svg>{/if}
</span>
