<script lang="ts">
  /**
   * "Full screen" of the paired page, in its bar (RemoteBar) and beside the way back of an open
   * screen (RemoteScreens), which has no bar: only where the browser offers the Fullscreen API
   * (lib/remote/view.ts `fullscreenButton`; not iPhone Safari), its words and `aria-pressed`
   * following `fullscreenchange`; a refused request leaves a short note for 4 s under the nearest
   * positioned ancestor (out of the flow), never an error. The caller gives the looks.
   */
  import { onMount } from 'svelte';
  import Maximize from '@lucide/svelte/icons/maximize';
  import Minimize from '@lucide/svelte/icons/minimize';
  import { fullscreenButton, fullscreenFailText } from '@/lib/remote/view';
  import { cn } from '@/lib/utils';

  let { class: cls = '', on = '', off = '', word = 'hidden' }: {
    class?: string;
    /** Classes while the page is full screen, and while it is not. */
    on?: string;
    off?: string;
    /** Classes of the words beside the icon. */
    word?: string;
  } = $props();

  let enabled = $state<unknown>(false);
  let active = $state(false);
  let note = $state<string | null>(null);
  const fs = $derived(fullscreenButton(enabled, active));
  onMount(() => {
    enabled = document.fullscreenEnabled;
    const sync = () => (active = !!document.fullscreenElement);
    sync();
    document.addEventListener('fullscreenchange', sync);
    return () => document.removeEventListener('fullscreenchange', sync);
  });
  $effect(() => {
    if (!note) return;
    const t = setTimeout(() => (note = null), 4000);
    return () => clearTimeout(t);
  });
  function toggle() {
    note = null;
    // Leaving or entering: a failure says which (it did not close, or did not open).
    const exiting = !!document.fullscreenElement;
    const failed = fullscreenFailText(exiting);
    let p: Promise<void> | void;
    try {
      p = exiting ? document.exitFullscreen() : document.documentElement.requestFullscreen();
    } catch {
      note = failed;
      return;
    }
    // Older engines return nothing; a refusal rejects: swallowed with the note.
    void Promise.resolve(p).catch(() => (note = failed));
  }
</script>

{#if fs.show}
  <button
    type="button"
    class={cn('inline-flex h-11 min-w-11 shrink-0 items-center justify-center gap-2 px-2 text-[13px] outline-none focus-visible:ring-2', cls, fs.pressed ? on : off)}
    aria-pressed={fs.pressed}
    aria-label={fs.label}
    data-fullscreen
    onclick={toggle}
  >
    {#if fs.pressed}<Minimize class="size-5" aria-hidden="true" />{:else}<Maximize class="size-5" aria-hidden="true" />{/if}<span class={word} aria-hidden="true">{fs.label}</span>
  </button>
{/if}
{#if note}<p class="bg-card text-foreground absolute top-full right-2 z-30 mt-1 rounded-md border px-2.5 py-1.5 text-[13px] whitespace-nowrap shadow-sm" role="status">{note}</p>{/if}
