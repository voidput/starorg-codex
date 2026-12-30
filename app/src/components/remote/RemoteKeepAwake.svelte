<script lang="ts">
  /**
   * "Keep screen on" of the paired page, beside Full screen (RemoteBar, and an open screen's
   * bar in RemoteScreens): lib/remote/keepAwake.ts holds the screen by the browser's wake lock
   * or, on plain http, a silent video out of sight. A kept "on" starts again with the first tap
   * after the page loads, and when a hidden page is seen again. A refusal leaves a short note
   * for 4 s, never an error. The caller gives the looks.
   */
  import { onMount } from 'svelte';
  import Sun from '@lucide/svelte/icons/sun';
  import { KEEP_AWAKE_FAILED, KeepAwake, hiddenVideo, keepAwakeButton, readKeepAwake, writeKeepAwake, type AwakeHow } from '@/lib/remote/keepAwake';
  import { cn } from '@/lib/utils';

  let { class: cls = '', on = '', off = '', word = 'hidden' }: { class?: string; on?: string; off?: string; word?: string } = $props();

  let how = $state<AwakeHow>('off');
  let note = $state<string | null>(null);
  const b = $derived(keepAwakeButton(how));
  const store = (): Storage | null => {
    try {
      return window.localStorage;
    } catch {
      return null;
    }
  };
  let keeper: KeepAwake | null = null;
  let wanted = false;

  async function hold(say: boolean) {
    if (!keeper) return;
    const ok = await keeper.start();
    how = keeper.how;
    if (!ok && say) note = KEEP_AWAKE_FAILED;
  }
  onMount(() => {
    const nav = navigator as Navigator & { wakeLock?: { request(type: 'screen'): Promise<{ release(): Promise<void> }> } };
    keeper = new KeepAwake({ wakeLock: nav.wakeLock ?? null, video: () => hiddenVideo(document) });
    wanted = readKeepAwake(store());
    // Starting needs a tap: a kept "on" waits for the first one anywhere.
    const first = () => {
      if (wanted && how === 'off') void hold(false);
    };
    const seen = () => {
      if (document.visibilityState === 'visible' && wanted) void hold(false);
    };
    document.addEventListener('pointerdown', first, { once: true });
    document.addEventListener('visibilitychange', seen);
    return () => {
      document.removeEventListener('pointerdown', first);
      document.removeEventListener('visibilitychange', seen);
      void keeper?.stop();
    };
  });
  $effect(() => {
    if (!note) return;
    const t = setTimeout(() => (note = null), 4000);
    return () => clearTimeout(t);
  });
  async function toggle() {
    note = null;
    if (!keeper) return;
    if (how === 'off') {
      wanted = true;
      await hold(true);
      if (how === 'off') wanted = false;
    } else {
      wanted = false;
      await keeper.stop();
      how = keeper.how;
    }
    writeKeepAwake(store(), wanted);
  }
</script>

<button
  type="button"
  class={cn('inline-flex h-11 min-w-11 shrink-0 items-center justify-center gap-2 px-2 text-[13px] outline-none focus-visible:ring-2', cls, b.pressed ? on : off)}
  aria-pressed={b.pressed}
  aria-label={b.label}
  data-keep-awake={how}
  onclick={toggle}
>
  <Sun class="size-5" aria-hidden="true" /><span class={word} aria-hidden="true">{b.label}</span>
</button>
{#if note}<p class="bg-card text-foreground absolute top-full right-2 z-30 mt-1 rounded-md border px-2.5 py-1.5 text-[13px] whitespace-nowrap shadow-sm" role="status">{note}</p>{/if}
