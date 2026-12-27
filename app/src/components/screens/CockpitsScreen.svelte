<script lang="ts">
  /**
   * Overlays & screens > Cockpits (docs/plans/specs/cockpit-group.md): the one place to open a cockpit (a
   * screen design shown live) and to set up where it opens.
   * 1. Open now (OpenNow.svelte): the open displays and the saved sets; then what the player's
   *    assistant drafted, when something waits (AssistantDrafts.svelte).
   * 2. The gallery: yours, ready-made (ReadyMade.svelte), from packs (PackScreens.svelte), and the
   *    classic pages last. Each card has Open (a display of its own, or that one to the front) and
   *    "Open on…" (OpenOn.svelte), with Edit or Duplicate in it.
   * 3. Display settings (DisplaySettings.svelte), closed by default; a link to the older "Display
   *    window" page opens it.
   * Making, importing, sharing and deleting stay in the Designer.
   */
  import PencilRuler from '@lucide/svelte/icons/pencil-ruler';
  import { Button } from '@/components/ui/button';
  import DesignSummary from '@/components/designer/DesignSummary.svelte';
  import AssistantDrafts from '@/components/designer/AssistantDrafts.svelte';
  import ReadyMade from '@/components/designer/ReadyMade.svelte';
  import PackScreens from '@/components/designer/PackScreens.svelte';
  import DisplaySettings from '@/components/telemetry/displays/DisplaySettings.svelte';
  import OpenNow from '@/components/telemetry/displays/OpenNow.svelte';
  import OpenOn from '@/components/telemetry/displays/OpenOn.svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import { cn } from '@/lib/utils';
  import { tick, untrack } from 'svelte';
  import DesignerFileNotice from '@/components/designer/DesignerFileNotice.svelte';
  import ThemePicker from '@/components/designer/ThemePicker.svelte';
  import { readTheme, writeTheme } from '@/lib/designer/themes';
  import { viewHere } from '@/lib/designer/show';
  import { duplicatePackScreen } from '@/lib/designer/addImport';
  import { MAX_DESIGNS, duplicateDesign, type Design } from '@/lib/designer/designs';
  import { copyName, freshId } from '@/lib/designer/editor';
  import { designsOf, putDesign } from '@/lib/designer/layouts';
  import { toContractError } from '@/lib/contract/client';
  import { toast } from '@/lib/stores/toast.svelte';
  import type { PackItem } from '@/lib/designer/packItems';
  import { designer } from '@/lib/designer/store.svelte';
  import { GALLERY_THEME_KEY, THEME_MAKER, inTheme, sampleValues, themeThere } from '@/lib/designer/viewer';
  import { app } from '@/lib/stores/app.svelte';
  import '@/components/designer/designer.css';

  designer.ensure();
  const sample = sampleValues('ship', 40);

  /** Every preview is drawn in it, and what is opened or duplicated here takes it. */
  let theme = $state(readTheme('gallery', GALLERY_THEME_KEY));
  function setTheme(v: string | null) {
    theme = v;
    writeTheme('gallery', v, GALLERY_THEME_KEY);
  }

  /** In this window, full: leaving it is Cockpit view, with its way back here. */
  const here = (id: string) => viewHere(id, true, theme);

  /** A display opened from a card further down adds a row at the top: the card stays under the pointer. */
  function keepPlace(node: HTMLElement) {
    const main = node.closest('main');
    if (!main || typeof ResizeObserver !== 'function') return;
    let h = node.offsetHeight;
    const o = new ResizeObserver(() => {
      const by = node.offsetHeight - h;
      h += by;
      if (by && node.getBoundingClientRect().bottom - by <= main.getBoundingClientRect().top) main.scrollTop += by;
    });
    o.observe(node);
    return { destroy: () => o.disconnect() };
  }

  let settings = $state(false);
  let settingsBtn = $state<HTMLButtonElement | null>(null);
  $effect(() => {
    // Once the gallery above it is there (`loaded` is set after a failed read too), or it would be pushed down.
    if (!app.displaySettings || !settingsBtn || !designer.loaded) return;
    const b = settingsBtn;
    untrack(() => {
      app.displaySettings = false;
      settings = true;
      // After the page took the focus for the navigation (App.svelte).
      void tick().then(() =>
        requestAnimationFrame(() => {
          b.focus({ preventScroll: true });
          b.scrollIntoView({ block: 'start' });
        }),
      );
    });
  });
  function edit(id: string) {
    designer.editNext = id;
    app.go('tele-designer');
  }
  const all = $derived(designsOf(designer.data));
  /** No room for another design of your own. */
  const noRoom = $derived(all.designs.length + all.others.length >= MAX_DESIGNS || designer.data.state === 'newer');
  async function duplicate(it: PackItem) {
    const d = await duplicatePackScreen(it, theme);
    if (d) edit(d.id);
  }
  /** A copy of yours or a ready-made one, as your own; it opens for editing. */
  async function duplicateDesigned(d: Design) {
    const mine = inTheme(duplicateDesign(d, freshId('design', designer.designs.map((x) => x.id)), copyName(d.name, designer.designs.map((x) => x.name))), theme, designer.looks);
    try {
      await designer.change((l) => putDesign(l, mine));
      edit(mine.id);
    } catch (e) {
      toast('error', 'Not copied', toContractError(e).message);
    }
  }
</script>

<!-- keepPlace does what the browser's own scroll anchoring does in some webviews only. -->
<div class="grid gap-5 [overflow-anchor:none]">
  <div use:keepPlace><OpenNow /></div>
  <div use:keepPlace class="dz empty:hidden">{#if designer.loaded}<AssistantDrafts {sample} full={noRoom} onedit={edit} />{/if}</div>
  <div class="dz grid gap-4">
    <div class="flex flex-wrap items-center gap-3">
      <p class="text-muted-foreground min-w-0 flex-1 text-[13px]">A cockpit is a set of live panels for one display: a second monitor, a touch strip, a tablet. Previews use made-up values.</p>
      <Button variant="outline" class="pointer-coarse:min-h-11" onclick={() => app.go('tele-designer')}><PencilRuler aria-hidden="true" /> Open the Designer</Button>
    </div>
    <DesignerFileNotice />
    {#if !designer.loaded}
      <p class="text-muted-foreground text-[13px]" role="status">Reading your cockpits…</p>
    {:else}
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span class="text-[13px] font-medium" aria-hidden="true">Theme</span>
        <ThemePicker label="Theme of the cockpits below" value={theme} onchange={setTheme} />
        <!-- UI redesign: a note only once a theme is picked; "each in its own look" is what the picker already says. -->
        {#if theme === THEME_MAKER || themeThere(theme, designer.looks)}<p class="text-muted-foreground min-w-48 flex-1 text-[12.5px]">{theme === THEME_MAKER ? 'The colours of the ship you fly. The pictures show a Drake ship.' : 'What you open or duplicate takes this theme.'}</p>{/if}
      </div>
      {#if designer.designs.length}
        <section class="grid gap-2" aria-labelledby="screens-yours">
          <h2 id="screens-yours" class="text-[15px] font-semibold">Yours <span class="text-muted-foreground text-[12.5px] font-normal">({designer.designs.length})</span></h2>
          <ul class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,300px),1fr))] gap-3" aria-label="Your cockpits">
            {#each designer.designs as d (d.id)}
              <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] gap-2 p-2.5">
                <DesignSummary design={d} {sample} {theme} />
                <div class="flex flex-wrap items-center gap-1 self-end">
                  <OpenOn design={d} {theme} full={noRoom} onhere={() => here(d.id)} onedit={() => edit(d.id)} onduplicate={() => void duplicateDesigned(d)} />
                </div>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
      <ReadyMade {theme}>
        {#snippet actions(d)}<OpenOn design={d} {theme} full={noRoom} onhere={() => here(d.id)} onduplicate={() => void duplicateDesigned(d)} />{/snippet}
      </ReadyMade>
      <PackScreens {sample} {theme}>
        {#snippet actions(it, pack)}<OpenOn design={{ id: it.ref, name: it.name }} {theme} from={pack} full={noRoom} onhere={() => here(it.ref)} onduplicate={() => void duplicate(it)} />{/snippet}
      </PackScreens>
      <section class="dz-box flex flex-wrap items-center gap-x-3 gap-y-2 p-2.5" aria-labelledby="screens-classic">
        <div class="grid min-w-48 flex-1 gap-0.5">
          <h2 id="screens-classic" class="text-[13.5px] font-semibold">Classic pages</h2>
          <p class="text-muted-foreground text-[12.5px]">The display's own pages from before cockpits: Cockpit, Missions, Session and Actions, one at a time.</p>
        </div>
        <div class="flex flex-wrap items-center gap-1"><OpenOn design={{ id: null, name: 'Classic pages' }} /></div>
      </section>
    {/if}
  </div>

  <section class="grid gap-3 border-t pt-3" aria-labelledby="display-settings">
    <h2 id="display-settings">
      <button bind:this={settingsBtn} type="button" class="focus-visible:ring-ring/60 flex min-h-8 w-full items-center gap-2 rounded-md text-left text-[15px] font-semibold outline-none focus-visible:ring-2 pointer-coarse:min-h-11" aria-expanded={settings} aria-controls="display-settings-body" onclick={() => (settings = !settings)}>
        <ChevronRight class={cn('size-4 shrink-0 transition-transform motion-reduce:transition-none', settings && 'rotate-90')} aria-hidden="true" />
        Display settings
        <span class="text-muted-foreground text-[12.5px] font-normal">sets, monitors, window mode, opening with the game</span>
      </button>
    </h2>
    <div id="display-settings-body" hidden={!settings}>{#if settings}<DisplaySettings />{/if}</div>
  </section>
</div>
