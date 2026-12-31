<script lang="ts">
  /**
   * One part of the app on or off (lib/designer/appSwitch.ts). Lit is what the app reports, never
   * what was tapped: a press shows as on its way until the app has answered. A paired device and
   * the designer's drawings have no app behind them: a still key.
   */
  import { getContext } from 'svelte';
  import type { AppSwitchEl } from '@/lib/designer/panel';
  import type { PageNav } from '@/lib/designer/keys';
  import { SWITCH_ICON, SWITCH_LABEL, followView, switchHost, switchView, type SwitchView } from '@/lib/designer/appSwitch';
  import KeyFace from './KeyFace.svelte';
  import KeyStill from './KeyStill.svelte';
  import '../controls.css';

  let { el, pressable, preview = false, px = 15, wide = 1 }: { el: AppSwitchEl; pressable: boolean; preview?: boolean; px?: number; wide?: number } = $props();

  const host = switchHost();
  const nav = getContext<(() => PageNav) | undefined>('cockpit-pages');
  $effect(() => {
    if (!preview && el.switch !== 'page_follow') return host?.hold();
  });
  const id = $derived(el.switch);
  const drawn = $derived<SwitchView>({ face: { look: 'on', tone: null, label: SWITCH_LABEL[id], word: 'On', icon: el.icon ?? SWITCH_ICON[id] }, reason: null, to: null });
  const view = $derived(preview ? drawn : id === 'page_follow' ? followView(nav?.() ?? null, el.icon) : switchView(id, host?.states ?? null, !!host, host?.busy(id) ?? false, el.icon));
  const note = $derived(preview || id === 'page_follow' ? null : (host?.note(id) ?? null));
  const on = $derived(view.face.look === 'on');

  function press() {
    if (view.to === null) return;
    if (id !== 'page_follow') host?.set(id, view.to);
    else if (view.to) nav?.().follow();
    else nav?.().hold();
  }
</script>

<div class="cp-button" data-app-switch={id}>
  {#if pressable && !preview && view.reason === null}
    <span class="cp-key" data-look={view.face.look}>
      <button type="button" class="cp-ab ab-btn" role="switch" aria-checked={on} aria-label="{view.face.label}: {view.face.word || 'not known yet'}{note ? `. ${note}` : ''}" aria-disabled={view.to === null ? 'true' : undefined} onclick={press}>
        <KeyFace face={view.face} answer={note ?? ''} {px} {wide} />
      </button>
    </span>
  {:else}
    <KeyStill face={view.face} reason={view.reason} {px} {wide} />
  {/if}
  <span class="cp-sr" role="status">{note ?? ''}</span>
</div>
