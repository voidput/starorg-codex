<script lang="ts">
  /**
   * One part of the app on or off (lib/designer/appSwitch.ts). Lit is what the app reports, never
   * what was tapped: a press shows as on its way until the app has answered. A paired device and
   * the designer's drawings have no app behind them: a still key. One that cannot be switched now is
   * dimmed; a press on it switches nothing and says why for a moment, as touch has no tooltip.
   */
  import { getContext } from 'svelte';
  import type { AppSwitchEl } from '@/lib/designer/panel';
  import type { PageNav } from '@/lib/designer/keys';
  import { reportKeyOff } from '@/lib/designer/keysOff.svelte';
  import { SWITCH_ICON, SWITCH_LABEL, followView, switchHost, switchView, type SwitchView } from '@/lib/designer/appSwitch';
  import KeyFace from './KeyFace.svelte';
  import KeyStill from './KeyStill.svelte';
  import PanelIcon from './PanelIcon.svelte';
  import '../controls.css';

  let { el, pressable, preview = false, px = 15, wide = 1, micro = false }: { el: AppSwitchEl; pressable: boolean; preview?: boolean; px?: number; wide?: number; /** An icon only, in the bar over a page (HeaderKeys.svelte): its name and state are in the tooltip, and for a moment under it after a press. */ micro?: boolean } = $props();

  /** How long a press on one that is off limits shows the reason: a sentence to read, not a word. */
  const WHY_MS = 4000;
  const host = switchHost();
  const nav = getContext<(() => PageNav) | undefined>('cockpit-pages');
  $effect(() => {
    if (!preview && el.switch !== 'page_follow') return host?.hold();
  });
  const id = $derived(el.switch);
  const drawn = $derived<SwitchView>({ face: { look: 'on', tone: null, label: SWITCH_LABEL[id], word: 'On', icon: el.icon ?? SWITCH_ICON[id] }, on: true, reason: null, to: null });
  const view = $derived(preview ? drawn : id === 'page_follow' ? followView(nav?.() ?? null, el.icon) : switchView(id, host?.states ?? null, !!host, host?.busy(id) ?? false, el.icon));
  const note = $derived(preview || id === 'page_follow' ? null : (host?.note(id) ?? null));
  const live = $derived(pressable && !preview && (view.reason === null || !!host || id === 'page_follow'));
  /** For the panel's head, as KeyStill does for a still one. */
  reportKeyOff(() => (live ? view.reason : null));
  let told = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => () => clearTimeout(timer));
  const spoken = $derived(`${view.face.label}: ${view.face.word || 'not known yet'}${view.reason ? `. ${view.reason}` : note ? `. ${note}` : ''}`);
  const said = $derived(note ?? (told ? view.reason : null) ?? '');

  let w = $state(0);
  let h = $state(0);
  // Over the whole key for its seconds: a header's key has no room for a third line. As large as fits, 11 px at least.
  const whyPx = $derived(Math.max(11, Math.min(px * 1.1, Math.sqrt((w * h) / (Math.max(1, said.length) * 0.62 * 1.25 * wide)) * 0.85)));

  function press() {
    // An icon alone does not say what it switched: its name and state show for a moment.
    if (view.reason !== null || micro) {
      told = true;
      clearTimeout(timer);
      timer = setTimeout(() => (told = false), view.reason !== null ? WHY_MS : 1800);
    }
    if (view.reason !== null) return;
    if (view.to === null) return;
    if (id !== 'page_follow') host?.set(id, view.to);
    else if (view.to) nav?.().follow();
    else nav?.().hold();
  }
</script>

{#if micro}
  <div class="mk" data-app-switch={id}>
    <svelte:element this={live ? 'button' : 'span'} type={live ? 'button' : undefined} class="mk-key" data-look={view.face.look} data-tone={view.face.tone ?? undefined} data-dim={view.reason !== null || undefined} role={live ? (view.on === null ? undefined : 'switch') : 'img'} aria-checked={live ? (view.on ?? undefined) : undefined} aria-label={spoken} aria-disabled={live && view.to === null ? 'true' : undefined} title={spoken} onclick={live ? press : undefined}>
      <span class="mk-face" aria-hidden="true"><PanelIcon name={view.face.icon!} class="mk-svg" />{#if view.face.look === 'moving' || view.face.tone === 'warn'}<i></i>{/if}</span>
    </svelte:element>
    {#if told || note}<span class="mk-said" aria-hidden="true">{spoken}</span>{/if}
    <span class="cp-sr" role="status">{said}</span>
  </div>
{:else}
<div class="cp-button" data-app-switch={id}>
  {#if live}
    <span class="cp-key" data-look={view.face.look} data-tone={view.face.tone ?? undefined} data-steady={(view.on && view.to === false && view.face.look === 'moving') || undefined} data-dim={view.reason !== null || undefined} title={view.reason ?? undefined}>
      <button type="button" class="cp-ab ab-btn" role={view.on === null ? undefined : 'switch'} aria-checked={view.on ?? undefined} aria-label="{view.face.label}: {view.face.word || 'not known yet'}{view.reason ? `. ${view.reason}` : note ? `. ${note}` : ''}" aria-disabled={view.to === null ? 'true' : undefined} onclick={press}>
        <KeyFace face={view.face} {px} {wide} />
        {#if said}<span class="why" aria-hidden="true" bind:clientWidth={w} bind:clientHeight={h} style:font-size="{whyPx}px"><span>{said}</span></span>{/if}
      </button>
    </span>
  {:else}
    <KeyStill face={view.face} reason={view.reason} {px} {wide} />
  {/if}
  <span class="cp-sr" role="status">{said}</span>
</div>
{/if}

<style>
  .mk {
    position: relative;
    display: flex;
  }
  .mk-key {
    display: grid;
    place-items: center;
    width: 30px;
    height: 32px;
    outline: none;
  }
  :global(.hk[data-touch]) .mk-key {
    width: 44px;
    height: 44px;
  }
  /* Lit and filled is on, an outline is off; dashed and dim cannot be switched now. */
  .mk-face {
    position: relative;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 1px solid var(--hk-edge);
    border-radius: 6px;
    color: var(--hk-muted);
    font-size: 15px;
  }
  :global(.hk[data-touch]) .mk-face {
    width: 34px;
    height: 34px;
    font-size: 18px;
  }
  .mk-face :global(.mk-svg) {
    width: 1em;
    height: 1em;
  }
  .mk-key[data-look='on'] .mk-face {
    border-color: var(--hk-accent);
    background: var(--hk-accent);
    color: var(--hk-on);
  }
  .mk-key[data-look='moving'] .mk-face {
    border-color: var(--hk-accent);
    color: var(--hk-text);
  }
  .mk-key[data-dim] .mk-face,
  .mk-key[data-look='unknown'] .mk-face {
    border-style: dashed;
    opacity: 0.55;
  }
  .mk-key:focus-visible .mk-face {
    outline: 2px solid var(--hk-text);
    outline-offset: 1px;
  }
  .mk-face i {
    position: absolute;
    top: -3px;
    right: -3px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--hk-accent);
  }
  .mk-key[data-tone='warn'] i {
    background: var(--hk-warn);
  }
  .mk-said {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: 40;
    width: max-content;
    max-width: 240px;
    padding: 5px 9px;
    border: 1px solid var(--hk-edge);
    border-radius: 6px;
    background: var(--hk-surface);
    color: var(--hk-text);
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.3;
    pointer-events: none;
  }
  /* On, and not working: an outline that stays. Only a press on its way has the running edge. */
  .cp-key[data-steady] .ab-btn::after {
    content: none;
  }
  /* Kept here, not in controls.css: the overlay over the game loads that one and never draws this. */
  .why {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    padding: 2px 6px;
    overflow: hidden;
    text-align: center;
    font-weight: 600;
    line-height: 1.2;
    color: var(--look-text);
    background: var(--look-surface);
  }
</style>
