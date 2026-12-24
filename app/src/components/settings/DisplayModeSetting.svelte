<script lang="ts">
  /**
   * Settings -> Add-ons -> Live telemetry -> Telemetry display window (docs/plans/specs/telemetry-display-window.md):
   * how the display window looks. Windowed (the OS title bar and edges) or Borderless (the touch
   * panel's look); while it is open also Fullscreen. A change applies to the open window at
   * once (Rust switches it, under Wayland by reopening it at its size) and is remembered for the
   * next open; the display's bar has the same choice. The same component sits in Settings and on
   * Cockpit > Display window (docs/plans/specs/cockpit-group.md): one setting, read from the
   * display's own state, never copied. `more`: a line under the hint (Settings links the page).
   * `stack`: the choice under the text, not beside it (the Live page's narrow settings drawer).
   */
  import { untrack, type Snippet } from 'svelte';
  import Segmented from '@/components/common/Segmented.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import { telemetryApi, type DisplayStatus } from '@/lib/contract/telemetry';
  import { DISPLAY_MODE_LABELS, type DisplayMode, type DisplaySlot } from '@/lib/display';
  import { savedFrame, setDisplayMode } from '@/lib/displayWindow';
  import { cn } from '@/lib/utils';

  let { more, label = 'Telemetry display window', stack = false, slot = 1 }: { more?: Snippet; /** The row's name (the Cockpit page names the window in its card). */ label?: string; stack?: boolean; /** Which display (give it a `{#key}`: read once). */ slot?: DisplaySlot } = $props();

  let status = $state<Pick<DisplayStatus, 'open' | 'mode'>>({ open: false, mode: null });
  let chosen = $state<DisplayMode>(untrack(() => savedFrame(slot)));
  let error = $state<string | null>(null);
  let busy = $state(false);

  $effect(() => {
    const mine = slot;
    let alive = true;
    const follow = (d: DisplayStatus) => {
      if (!alive || d.slot !== mine) return;
      status = d;
      chosen = d.open && d.mode ? d.mode : savedFrame(mine);
    };
    telemetryApi
      .displayStatus(mine)
      .then(follow)
      .catch(() => {});
    const off = api.onTelemetryDisplay(follow);
    return () => {
      alive = false;
      void off.then((f) => f());
    };
  });

  const options = $derived(
    (status.open ? (['windowed', 'borderless', 'fullscreen'] as const) : (['windowed', 'borderless'] as const)).map((id) => ({ id: id as DisplayMode, label: DISPLAY_MODE_LABELS[id] })),
  );

  async function pick(m: DisplayMode) {
    error = null;
    busy = true;
    try {
      const st = await setDisplayMode(m, slot);
      if (st.open) status = st;
      chosen = st.open && st.mode ? st.mode : savedFrame(slot);
    } catch (e) {
      error = toContractError(e).message;
      chosen = status.open && status.mode ? status.mode : savedFrame(slot);
    } finally {
      busy = false;
    }
  }
</script>

<div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 rounded-md border px-3 py-2" id="tele-display-mode" data-setting-row>
  <div class={cn('grid min-w-48 flex-1 gap-0.5', stack && 'basis-full')}>
    <span id="tele-display-mode-label" class="text-[12.5px] font-medium">{label}</span>
    <span class="text-muted-foreground text-[12px]">
      Windowed has a title bar and edges to resize it; Borderless suits a touch panel (drag its bar to move it, its edges to resize it with a mouse).{status.open ? ' Applies to the open window now.' : ' Used the next time it opens; Fullscreen is in its bar.'}
    </span>
    {#if more}<span>{@render more()}</span>{/if}
    {#if error}<span class="text-destructive text-[12px]" role="alert">{error}</span>{/if}
  </div>
  <Segmented ariaLabel={label} size="sm" {options} value={chosen} disabled={busy} onchange={(m) => void pick(m)} />
</div>
