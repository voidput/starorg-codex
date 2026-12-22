<script lang="ts">
  /**
   * The primary Apply action (spec 9.1: one of the three chamfer + glow places). The focus ring is
   * drawn inside (a dark line 2px in from the edge): the chamfer clip-path would cut an outer ring away.
   *
   * `tone="warning"` is "Apply when game closes" (spec apply-on-game-close): yellow while the game
   * runs, a toggle (`pressed` = queued: outlined and inset, a check on the clock; click again to
   * cancel; the words in the foreground colour, as the warning hue on its own tint is under
   * 4.5:1 in the light theme, the outline and the clock in the warning hue). A toggle keeps one accessible name (`ariaLabel`) while its visible words change, so
   * a screen reader hears "Apply when LIVE closes, toggle button, pressed", not the new words
   * plus "pressed".
   */
  import Rocket from '@lucide/svelte/icons/rocket';
  import AlarmClock from '@lucide/svelte/icons/alarm-clock';
  import AlarmClockCheck from '@lucide/svelte/icons/alarm-clock-check';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { cn } from '@/lib/utils';

  let {
    label,
    busy = false,
    disabled = false,
    onclick,
    describedby = undefined,
    title = undefined,
    tone = 'primary',
    pressed = undefined,
    ariaLabel = undefined,
    class: className = '',
  }: {
    label: string;
    busy?: boolean;
    disabled?: boolean;
    onclick: () => void;
    describedby?: string;
    title?: string;
    tone?: 'primary' | 'warning';
    /** A toggle (`aria-pressed`); undefined = a plain button. */
    pressed?: boolean;
    /** A fixed accessible name (toggles); undefined = the visible label. */
    ariaLabel?: string;
    class?: string;
  } = $props();
</script>

<button
  type="button"
  class={cn(
    'chamfer-sm inline-flex h-9 items-center gap-2 px-4 text-[13px] font-semibold outline-none transition-shadow disabled:pointer-events-none disabled:opacity-50',
    tone === 'primary' && 'bg-primary text-primary-foreground shadow-glow-sm hover:shadow-glow-md focus-visible:shadow-[inset_0_0_0_2px_var(--primary),inset_0_0_0_4px_var(--primary-foreground)]',
    tone === 'warning' && !pressed && 'bg-warning text-background hover:brightness-110 focus-visible:shadow-[inset_0_0_0_2px_var(--warning),inset_0_0_0_4px_var(--background)]',
    tone === 'warning' &&
      pressed &&
      'bg-warning/15 text-foreground hover:bg-warning/25 shadow-[inset_0_0_0_1.5px_var(--warning),inset_0_2px_6px_rgb(0_0_0/0.25)] focus-visible:shadow-[inset_0_0_0_3px_var(--warning),inset_0_2px_6px_rgb(0_0_0/0.25)]',
    className,
  )}
  disabled={disabled || busy}
  aria-busy={busy}
  aria-pressed={pressed}
  aria-label={ariaLabel}
  aria-describedby={describedby}
  {title}
  {onclick}
>
  {#if busy}<LoaderCircle class="size-4 animate-spin" aria-hidden="true" />{:else if tone === 'warning' && pressed}<AlarmClockCheck class="text-warning size-4" aria-hidden="true" />{:else if tone === 'warning'}<AlarmClock class="size-4" aria-hidden="true" />{:else}<Rocket class="size-4" aria-hidden="true" />{/if}
  {label}
</button>
