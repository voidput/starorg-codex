<script lang="ts">
  /**
   * The Screens tab of the paired page (docs/plans/specs/telemetry-lan-view.md, "Screens on
   * devices"): the list of screens this device may show, and the open one over the whole page.
   * The only lazy chunk of the page (src-tauri/src/lan/assets.rs `LAZY_SCREENS`): it brings the
   * designer's drawing part, loaded when the tab is first opened.
   *
   * - The list: the ready-made screens (they are in this chunk) and the user's own (from the PC),
   *   best for this device's shape first; read again when this device turns.
   *   Marked in it: the screen set for this device on the PC, and the one that was open last.
   * - A screen that is not on the PC any more: `ongone`, and the page shows the list with a line
   *   that says so (`gone`).
   * - The open screen: DesignViewer, touch (swipe between pages, page logic, 44 px). Its panels
   *   and looks go through the same parsers as the app's own file (`loadLayouts`), into this
   *   page's designer store: nothing here can save.
   *   Its bar has "Full screen" where the browser offers it, beside the way back; not on an
   *   upright phone, where the page tabs need the room (the list's own bar has it).
   * - The theme is picked here and kept on this device: it has every built-in look in its own page,
   *   so the PC is asked for nothing (the user's own looks come only with a screen that names them).
   * - Its values: only the signals the design reads (`api.want`), 5 times a second at most, none
   *   while the page is hidden and none once it is closed.
   * - Its buttons are the app's ActionButton over this page's one press path
   *   (lib/stores/controls.svelte.ts): dimmed with the reason when the PC does not allow them.
   */
  import '@/components/designer/designer.css';
  import { onDestroy, untrack } from 'svelte';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import RemoteFullscreen from '@/components/remote/RemoteFullscreen.svelte';
  import RemoteKeepAwake from '@/components/remote/RemoteKeepAwake.svelte';
  import DesignViewer from '@/components/designer/DesignViewer.svelte';
  import { BUILTIN_DESIGNS } from '@/lib/designer/builtins/designs';
  import { SHAPE_LABEL, parseDesign, type Design } from '@/lib/designer/designs';
  import { emptyLayouts, loadLayouts } from '@/lib/designer/layouts';
  import { signalsForDesign } from '@/lib/designer/deviceSignals';
  import { forDevice, headerFor } from '@/lib/designer/headers';
  import { MAKER_NAME, readTheme, themeGroups, writeTheme } from '@/lib/designer/themes';
  import { THEME_MAKER } from '@/lib/designer/viewer';
  import { shapeOf } from '@/lib/designer/shapes';
  import { designer } from '@/lib/designer/store.svelte';
  import type { CockpitLayoutsView } from '@/lib/contract/cockpit';
  import { followPage } from '@/lib/followPage';
  import { REMOTE_THEME_KEY, fitsShape, sortScreens, type RemoteScreensApi, type ScreenItem } from '@/lib/remote/screens';
  import { telemetry } from '@/lib/stores/telemetry.svelte';

  let { api, open, turn = 0, set = null, last = null, gone = false, lost = false, onopen, ongone }: {
    api: RemoteScreensApi;
    /** The open screen's id; null: the list. */
    open: string | null;
    /** Counts the PC's choices: the same screen again is read again. */
    turn?: number;
    /** The screen set for this device on the PC. */
    set?: string | null;
    /** The screen that was open last. */
    last?: string | null;
    /** The screen that should open is not on the PC any more. */
    gone?: boolean;
    lost?: boolean;
    onopen: (id: string | null) => void;
    ongone: () => void;
  } = $props();

  let w = $state(typeof window === 'undefined' ? 0 : window.innerWidth);
  let h = $state(typeof window === 'undefined' ? 0 : window.innerHeight);
  const shape = $derived(shapeOf(w, h));
  const context = $derived(followPage(telemetry.context, telemetry.frame?.snapshot));

  // ---- the theme -------------------------------------------------------------------------------
  let theme = $state(readTheme('device', REMOTE_THEME_KEY));
  const themes = themeGroups({});
  function pickTheme(v: string | null) {
    theme = v;
    writeTheme('device', v, REMOTE_THEME_KEY);
  }

  // ---- the list --------------------------------------------------------------------------------
  const ready: ScreenItem[] = BUILTIN_DESIGNS.map((b) => ({
    id: b.design.id,
    name: b.design.name,
    about: b.about,
    shape: b.design.hints.shape,
    shapes: (['strip', 'wide', 'desk', 'tall', 'column'] as const).filter((s) => b.design.pages.every((p) => p.forms[s])),
    made_for: b.design.made_for ?? null,
    pages: b.design.pages.length,
    own: false,
  }));
  let own = $state.raw<ScreenItem[]>([]);
  let listError = $state<string | null>(null);
  async function read() {
    listError = null;
    try {
      own = await api.list();
    } catch (e) {
      listError = e instanceof Error && e.message ? e.message : 'The PC did not answer.';
    }
  }
  const items = $derived(sortScreens([...own, ...ready], shape));
  // Read each time the list shows: a screen saved on the PC meanwhile is there.
  $effect(() => {
    if (open === null) untrack(() => void read());
  });

  // ---- the open screen -------------------------------------------------------------------------
  let design = $state.raw<Design | null>(null);
  let error = $state<string | null>(null);
  let loads = 0;
  function show(d: Design) {
    const header = headerFor(designer.data.headers, 'device', designer.panels);
    api.want(signalsForDesign(d, designer.panels, theme, header && forDevice(header)));
    design = d;
  }
  /** What the PC sent, read as strictly as a file. */
  const fromPc = (panels: unknown, looks: unknown, header: unknown) =>
    loadLayouts({ state: 'ok', doc: { v: 1, rev: 0, panels, looks, layouts: [], overlays: {}, ...(typeof header === 'string' ? { headers: { default: header } } : {}) } } as unknown as CockpitLayoutsView);
  async function load(id: string | null) {
    const n = ++loads;
    design = null;
    error = null;
    api.want(null);
    if (id === null) return;
    const b = BUILTIN_DESIGNS.find((x) => x.design.id === id);
    if (b) {
      // Its own panels are in the page; a header row the player set is on the PC. An older PC, or no answer: none.
      const h = await api.header().catch(() => null) as { header?: unknown; panel?: unknown } | null;
      if (n !== loads) return;
      const id = typeof h?.header === 'string' ? h.header : null;
      designer.data = id ? fromPc(h?.panel ? { [id]: h.panel } : {}, {}, id) : emptyLayouts();
      show(b.design);
      return;
    }
    try {
      const v = (await api.one(id)) as { design?: unknown; panels?: unknown; looks?: unknown; header?: unknown } | null;
      if (n !== loads) return;
      const d = parseDesign(v?.design);
      if (!d) throw new Error('This screen could not be read.');
      designer.data = fromPc(v?.panels ?? {}, v?.looks ?? {}, v?.header);
      show(d.design);
    } catch (e) {
      if (n !== loads) return;
      if ((e as { code?: unknown } | null)?.code === 'not-found') ongone();
      else error = e instanceof Error && e.message ? e.message : 'The PC did not answer.';
    }
  }
  $effect(() => {
    const id = open;
    void turn;
    untrack(() => void load(id));
  });
  onDestroy(() => {
    loads++;
    api.want(null);
  });
  /** The way back gets the focus, for a keyboard or a screen reader. */
  const focus = (node: HTMLElement) => node.focus({ preventScroll: true });
</script>

<svelte:window bind:innerWidth={w} bind:innerHeight={h} />

{#snippet back()}
  <button type="button" use:focus aria-label="Back to the list of screens" class="flex min-h-11 min-w-11 shrink-0 items-center justify-center gap-1 rounded-md border border-current/25 px-2 text-[13px] outline-none focus-visible:ring-2 focus-visible:ring-current/70" onclick={() => onopen(null)}>
    <ChevronLeft class="size-5" aria-hidden="true" /><span class="hidden min-[600px]:inline" aria-hidden="true">Screens</span>
  </button>
{/snippet}

{#snippet viewerBar()}
  <span class="relative flex shrink-0 gap-2">
    <RemoteFullscreen class="hidden rounded-md border border-current/25 min-[600px]:inline-flex focus-visible:ring-current/70" word="hidden min-[900px]:inline" />
    <RemoteKeepAwake class="rounded-md border border-current/25 focus-visible:ring-current/70" on="bg-white/15" />
    {@render back()}
  </span>
{/snippet}

{#if open !== null}
  {#if design}
    <div class="flex h-full min-h-0 flex-col" data-remote-screen={design.id}>
      {#if lost}<p class="bg-warning/15 border-warning/40 text-foreground shrink-0 border-b px-4 py-2 text-[14px]" role="status">Lost the connection to your PC. Trying again… What is shown is from before.</p>{/if}
      <div class="min-h-0 flex-1">
        {#key design.id}
          <DesignViewer {design} win="device" {theme} input="touch" {context} bar={viewerBar} />
        {/key}
      </div>
    </div>
  {:else}
    <div class="grid justify-items-start gap-3 p-4">
      {@render back()}
      <p class="text-muted-foreground text-[15px]" role={error ? 'alert' : 'status'}>{error ?? 'Opening the screen…'}</p>
      {#if error}<button type="button" class="bg-primary text-primary-foreground focus-visible:ring-ring/60 inline-flex h-11 items-center rounded-lg px-5 text-[15px] font-medium outline-none focus-visible:ring-2" onclick={() => void load(open)}>Try again</button>{/if}
    </div>
  {/if}
{:else}
  <div class="grid gap-3 p-3" data-remote-screens>
    {#if gone}<p class="text-[15px] font-medium" role="alert" data-screen-gone>That screen is not on the PC any more. Pick another one.</p>{/if}
    <p class="text-muted-foreground text-[14px]">Tap one to open it over the whole page. Best for this device as you hold it now first.</p>
    <label class="flex flex-wrap items-center gap-x-3 gap-y-1 text-[14px]">
      <span class="font-medium">Theme</span>
      <select class="border-input bg-background focus-visible:ring-ring/60 h-11 min-w-0 max-w-full rounded-md border px-3 text-[15px] outline-none focus-visible:ring-2" value={theme ?? ''} onchange={(e) => pickTheme(e.currentTarget.value || null)} data-remote-theme>
        <option value="">Each screen's own</option>
        <option value={THEME_MAKER}>{MAKER_NAME}</option>
        {#each themes as g (g.key)}<optgroup label={g.label}>{#each g.items as x (x.id)}<option value={x.id}>{x.name}</option>{/each}</optgroup>{/each}
      </select>
    </label>
    {#if listError}
      <p class="text-[14px]" role="alert">
        Your own screens could not be read: {listError}
        <button type="button" class="focus-visible:ring-ring/60 ml-1 inline-flex min-h-11 items-center rounded-md px-2 font-medium underline outline-none focus-visible:ring-2" onclick={() => void read()}>Try again</button>
      </p>
    {/if}
    <ul class="grid gap-2 [grid-template-columns:repeat(auto-fill,minmax(min(100%,19rem),1fr))]">
      {#each items as s (s.id)}
        <li>
          <button type="button" class="bg-card/60 focus-visible:ring-ring/60 grid min-h-16 w-full content-start gap-1 rounded-lg border p-3 text-left outline-none focus-visible:ring-2" onclick={() => onopen(s.id)}>
            <span class="flex flex-wrap items-baseline gap-x-2"><span class="text-[16px] font-semibold">{s.name}</span><span class="text-muted-foreground text-[12.5px]">{s.own ? 'Yours' : 'Ready-made'}</span>
              {#if s.id === set}<span class="text-primary text-[12.5px] font-medium">Set on the PC</span>{/if}
              {#if s.id === last}<span class="text-[12.5px] font-medium">Last open</span>{/if}</span>
            {#if s.about}<span class="text-muted-foreground text-[13px]">{s.about}</span>{/if}
            <span class="text-muted-foreground text-[12.5px]">{s.pages} {s.pages === 1 ? 'page' : 'pages'} · {s.shape && s.shape === shape ? 'made for this shape' : fitsShape(s, shape) ? 'arranged for this shape too' : s.shape ? `made for ${SHAPE_LABEL[s.shape]}` : 'arranged by itself'}</span>
          </button>
        </li>
      {/each}
    </ul>
  </div>
{/if}
