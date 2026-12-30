<script lang="ts">
  /**
   * `emotes`: every emote the game lists, as keys (ControlKey: the app's gate, one tap one action),
   * as many as fit, with Previous and Next where they do not all (lib/designer/emotesPart.ts). The
   * page is kept while the panel is on screen. While the list is not read: one line that says what it
   * waits for, no keys. On a view-only screen and in the designer's previews the keys only show.
   */
  import { emoteStep, emotesFit, emotesOf, emotesPage, emotesWait, SAMPLE_EMOTES } from '@/lib/designer/emotesPart';
  import type { KeyFaceView } from '@/lib/designer/keys';
  import { controls } from '@/lib/stores/controls.svelte';
  import { humanName } from '@/lib/telemetry';
  import ControlKey from './ControlKey.svelte';
  import KeyFace from './KeyFace.svelte';
  import KeyStill from './KeyStill.svelte';
  import '../controls.css';

  let { pressable, preview = false, px = 15, wide = 1 }: { pressable: boolean; preview?: boolean; px?: number; wide?: number } = $props();

  let w = $state(0);
  let h = $state(0);
  let grid = $state<HTMLDivElement | null>(null);
  const read = $derived(emotesOf(controls.list));
  const all = $derived(preview && !read?.length ? SAMPLE_EMOTES : (read ?? []));
  const names = $derived(all.map((e) => e.label));
  const fit = $derived(emotesFit(names, w, h, wide));
  let turned = $state(0);
  const page = $derived(emotesPage(turned, fit.pages));
  const shown = $derived(all.slice(page * fit.per, (page + 1) * fit.per));
  /** One text size for every key of every page. */
  const longest = $derived(names.reduce((a, b) => (b.length > a.length ? b : a), ''));
  const face = (label: string): KeyFaceView => ({ look: 'plain', tone: null, label, word: '' });

  function turn(by: number) {
    const to = page + by;
    if (to >= 0 && to < fit.pages) turned = to;
  }
  /** Arrow keys go between the keys of a page; Tab still goes on to Previous and Next. */
  function move(e: KeyboardEvent) {
    const keys = [...(grid?.querySelectorAll<HTMLElement>('[data-emote] button') ?? [])];
    const at = keys.findIndex((k) => k === document.activeElement);
    const next = at < 0 ? null : emoteStep(at, keys.length, fit.cols, e.key);
    if (next === null) return;
    e.preventDefault();
    keys[next]?.focus();
  }
</script>

{#snippet pageKey(by: -1 | 1, name: string)}
  {const end = $derived(page + by < 0 || page + by >= fit.pages)}
  <span class="cp-key" data-page data-look="off" data-dim={end || undefined}>
    {#if preview}
      <span class="cp-ab"><span class="ab-btn"><KeyFace face={{ look: 'off', tone: null, label: '', word: '', icon: by < 0 ? 'chevron-left' : 'chevron-right' }} {px} {wide} /></span></span>
    {:else}
      <button type="button" class="cp-ab ab-btn" aria-label={name} title={name} aria-disabled={end ? 'true' : undefined} onclick={() => turn(by)}>
        <KeyFace face={{ look: 'off', tone: null, label: '', word: '', icon: by < 0 ? 'chevron-left' : 'chevron-right' }} {px} {wide} />
      </button>
    {/if}
  </span>
{/snippet}

<div class="cp-emotes" data-pager={fit.pager ?? undefined} role="group" aria-label="Emotes" bind:clientWidth={w} bind:clientHeight={h}>
  {#if !all.length}
    <p class="cp-emotes-wait" role="status">{emotesWait({ ready: controls.ready, read: read !== null, error: controls.loadError !== null })}</p>
  {:else if w > 0 && h > 0}
    <!-- svelte-ignore a11y_no_static_element_interactions: the keys inside are the controls; this only moves the focus between them. -->
    <div class="cp-emotes-keys" bind:this={grid} onkeydown={move} style:--cols={fit.cols} style:--rows={fit.rows}>
      {#each shown as e (e.action)}
        <span class="cp-emote" data-emote>
          {#if pressable && !preview}
            <ControlKey action={e.action} face={face(e.label)} like={longest} {px} {wide} />
          {:else}
            <KeyStill face={face(e.label)} like={longest} {px} {wide} words="{humanName(e.action)}, {preview ? 'preview' : 'view only'}" />
          {/if}
        </span>
      {/each}
    </div>
    {#if fit.pager}
      <div class="cp-emotes-pager">
        {@render pageKey(-1, 'Previous emotes')}
        <span class="cp-emotes-count" aria-hidden="true">{page + 1} / {fit.pages}</span>
        {@render pageKey(1, 'Next emotes')}
      </div>
      <span class="cp-sr" aria-live="polite">Page {page + 1} of {fit.pages}</span>
    {/if}
  {/if}
</div>
