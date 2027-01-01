<script lang="ts">
  /**
   * A side drawer of the Live telemetry page, so the cockpit stays in view (Telemetry
   * settings, Pair a device). It covers the right side of the page area (`#main`) from top to bottom,
   * below the app header:
   * - docked when that area is wide ([`drawerMode`]): the page makes room (`reserve`, bound by
   *   the screen) and stays usable; a non-modal region;
   * - over the page when narrow: a dimmed page behind it (click closes), focus kept inside,
   *   the page's own scroll locked; a modal dialog.
   * Esc and the close button close it (`onclose`). On open the close button takes focus; on
   * close focus goes back to the button that opened it (`returnTo`).
   * It slides in from the right edge and fades (lib/motion.ts `slide`: transform and opacity only),
   * the dimmed page fades; under reduce motion both show at once. Solid (spec 3.1: glass only
   * where the game is behind), so moving it repaints nothing under it.
   */
  import { tick, type Component, type Snippet } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import { DRAWER_WIDTH, drawerMode } from '@/lib/sideDrawer';
  import { MOTION, leave, rise, slide } from '@/lib/motion';

  let {
    id,
    title,
    icon: Icon,
    open,
    onclose,
    returnTo,
    reserve = $bindable(0),
    children,
  }: { id: string; title: string; icon: Component<{ class?: string }>; open: boolean; onclose: () => void; returnTo: string; reserve?: number; children: Snippet } = $props();

  let box = $state({ top: 0, right: 0, bottom: 0, width: 0, padRight: 0 });
  let el = $state<HTMLElement | null>(null);
  let closeBtn = $state<HTMLElement | null>(null);

  const mode = $derived(drawerMode(box.width));
  const width = $derived(Math.min(DRAWER_WIDTH, box.width || DRAWER_WIDTH));

  // Follow #main's box (window resize, sidebar fold) while open.
  $effect(() => {
    if (!open) return;
    const main = document.getElementById('main');
    if (!main) return;
    const measure = () => {
      const r = main.getBoundingClientRect();
      const right = window.innerWidth - (r.left + main.clientWidth);
      box = { top: r.top, right, bottom: window.innerHeight - r.bottom, width: main.clientWidth, padRight: parseFloat(getComputedStyle(main).paddingRight) || 0 };
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(main);
    window.addEventListener('resize', measure);
    return () => {
      ro.disconnect();
      window.removeEventListener('resize', measure);
    };
  });

  // The page makes room while docked (the drawer width plus a gap, less #main's own padding).
  $effect(() => {
    reserve = open && mode === 'dock' ? Math.max(0, width + 16 - box.padRight) : 0;
  });

  // Over the page: its own scroll is locked while the drawer is open.
  $effect(() => {
    if (!(open && mode === 'overlay')) return;
    const main = document.getElementById('main');
    if (!main) return;
    const before = main.style.overflow;
    main.style.overflow = 'hidden';
    return () => {
      main.style.overflow = before;
    };
  });

  // Focus: the close button on open, the opener on close.
  let wasOpen = false;
  $effect(() => {
    const o = open;
    if (o && !wasOpen) void tick().then(() => closeBtn?.focus());
    else if (!o && wasOpen) document.getElementById(returnTo)?.focus();
    wasOpen = o;
  });

  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
      return;
    }
    // Modal only over the page: Tab cycles inside.
    if (e.key !== 'Tab' || mode !== 'overlay' || !el) return;
    const items = [...el.querySelectorAll<HTMLElement>('a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])')].filter((n) => n.offsetParent !== null);
    if (!items.length) return;
    const first = items[0]!;
    const last = items[items.length - 1]!;
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }
</script>

{#if open}
  {#if mode === 'overlay'}
    <div class="bg-background/55 fixed z-30" in:rise={{ y: 0, duration: MOTION.base }} out:leave style="top: {box.top}px; right: {box.right}px; bottom: {box.bottom}px; width: {box.width}px" aria-hidden="true" onclick={onclose}></div>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <aside
    bind:this={el}
    {id}
    role={mode === 'overlay' ? 'dialog' : 'region'}
    aria-modal={mode === 'overlay' ? 'true' : undefined}
    aria-labelledby="{id}-title"
    class="bg-popover fixed z-40 flex flex-col border-l shadow-[-18px_0_40px_rgb(0_0_0/0.35)]"
    in:slide={{ x: 32 }}
    out:leave={{ x: 32 }}
    style="top: {box.top}px; right: {box.right}px; bottom: {box.bottom}px; width: {width}px"
    onkeydown={keydown}
  >
    <div class="flex items-center gap-2 px-4 pt-3.5 pb-3">
      <span class="text-muted-foreground contents" aria-hidden="true"><Icon class="size-4" /></span>
      <h2 id="{id}-title" class="text-[16px] font-semibold">{title}</h2>
      <Button bind:ref={closeBtn} size="icon-sm" variant="outline" class="ml-auto" aria-label="Close {title.toLowerCase()}" title="Close (Esc)" onclick={onclose}><X aria-hidden="true" /></Button>
    </div>
    {@render children()}
  </aside>
{/if}
