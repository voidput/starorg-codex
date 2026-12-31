<script lang="ts">
  /**
   * Cockpit view (docs/plans/specs/v2-panel-designer.md 5.4): one cockpit live in this window, or
   * full window (Escape leaves it). Not in the sidebar: Cockpits ("This window", which opens it in
   * full window) and the Designer lead here, and "Back to Cockpits" leads back. This window's input
   * kind is set here (Automatic: a coarse pointer is touch), never stored in the design. The stream
   * runs while the page is open, as on Live telemetry.
   */
  import Maximize from '@lucide/svelte/icons/maximize';
  import Minimize from '@lucide/svelte/icons/minimize';
  import Copy from '@lucide/svelte/icons/copy';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import PencilRuler from '@lucide/svelte/icons/pencil-ruler';
  import { Button } from '@/components/ui/button';
  import * as Dialog from '@/components/ui/dialog';
  import Segmented from '@/components/common/Segmented.svelte';
  import { onSwitchAsk } from '@/lib/stores/appSwitches.svelte';
  import DesignViewer from '@/components/designer/DesignViewer.svelte';
  import DesignerFileNotice from '@/components/designer/DesignerFileNotice.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { missingScreen, showInView } from '@/lib/designer/show';
  import { groupKey, groupLabel, packGroups } from '@/lib/designer/packItems';
  import { MAX_DESIGNS, SHAPE_LABEL, designPanelRefs, duplicateDesign, type Design } from '@/lib/designer/designs';
  import { BUILTIN_DESIGNS, builtinDesignOf } from '@/lib/designer/builtins/designs';
  import { readyDesigns } from '@/lib/stores/readyDesigns.svelte';
  import { copyName, freshId } from '@/lib/designer/editor';
  import { designsOf, putDesign } from '@/lib/designer/layouts';
  import { toContractError } from '@/lib/contract/client';
  import { signalsOf } from '@/lib/designer/panel';
  import AlertNow from '@/components/telemetry/AlertNow.svelte';
  import LogWatchNotice from '@/components/telemetry/LogWatchNotice.svelte';
  import { shapeOf } from '@/lib/designer/shapes';
  import { VIEW_DESIGN_KEY, VIEW_INPUT_KEY, parseInputChoice, pickDesign, screenInput, panelFor, inTheme } from '@/lib/designer/viewer';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import { viewPlaces } from '@/lib/stores/viewPlaces.svelte';
  import ThemePicker from '@/components/designer/ThemePicker.svelte';
  import { readTheme, writeTheme } from '@/lib/designer/themes';
  import OpenOn from '@/components/telemetry/displays/OpenOn.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import { followPage } from '@/lib/followPage';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { createTelemetryView } from '@/lib/stores/telemetryView.svelte';
  import { onDestroy, onMount, untrack } from 'svelte';
  import PressConfirm from '@/components/telemetry/controls/PressConfirm.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import { localPad, mainReady } from '@/lib/actionsPad';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import '@/components/designer/designer.css';
  import { swapIn } from '@/lib/motion';

  designer.ensure();
  // Live signals: the stream starts (or is joined) when the page opens and is let go when it
  // closes, as on the Live telemetry page; the display window keeps it if it holds it too.
  const tv = createTelemetryView({ autoStart: true, missionsPollMs: () => 0 });
  onDestroy(() => void telemetry.release());
  // Buttons: the Live telemetry page's gate and press book (lib/stores/controls.svelte.ts):
  // "Allow game actions", no replay; dangerous actions ask in this page's dialog. A question
  // still open when the page closes is dropped, never shown later on another page.
  controls.configure({ transport: localPad(telemetryApi), listWhen: 'always' });
  const ready = $derived(mainReady({ settings: tv.st?.settings, replay: !!tv.replay }));
  $effect(() => {
    const r = ready;
    const up = tv.connected;
    untrack(() => controls.sync(r, up));
  });
  onDestroy(() => {
    controls.confirmOpen = false;
    controls.confirm = null;
  });

  const uid = $props.id();
  const read = (k: string) => {
    try {
      return localStorage.getItem(k);
    } catch {
      return null;
    }
  };
  const write = (k: string, v: string | null) => {
    try {
      if (v === null) localStorage.removeItem(k);
      else localStorage.setItem(k, v);
    } catch {
      /* storage blocked: for this visit only */
    }
  };
  const next = app.viewNext;
  app.viewNext = null;
  let chosen = $state(next?.id ?? read(VIEW_DESIGN_KEY('main')));
  let theme = $state(next ? next.theme : readTheme('main'));
  let inputChoice = $state<string>(parseInputChoice(read(VIEW_INPUT_KEY('main'))) ?? 'auto');
  /** Asked for by a card's "This window": at once, as soon as there is something to show. */
  let full = $state(!!next?.full);
  // An app switch pressed on it asks its question in this window: over the page, not under the full view.
  onMount(() => onSwitchAsk(() => (full = false)));
  let box = $state({ w: 0, h: 0 });
  const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
  const design = $derived(pickDesign(designer.shown, chosen));
  // Another cockpit picked here: the new one fades up in place (lib/motion.ts); never on open.
  let frameEl = $state<HTMLElement | null>(null);
  let shownId = '';
  $effect(() => {
    const id = design?.id ?? '';
    untrack(() => {
      if (shownId && id && id !== shownId) swapIn(frameEl);
      shownId = id;
    });
  });
  /** The chosen screen is a pack's and the pack is gone or switched off: its place says so. */
  const gone = $derived(missingScreen('main', chosen));
  const packs = $derived(packGroups(designer.packItems, 'screen'));
  /** The signals of every panel on it (for the log watches it needs). */
  const signalIds = $derived(
    design ? designPanelRefs(design).flatMap((ref) => {
      const panel = panelFor(ref, designer.panels);
      return panel ? signalsOf(panel) : [];
    }) : [],
  );
  const readyMade = $derived(!!design && !!builtinDesignOf(design.id) && !designer.designs.some((d) => d.id === design.id));
  const noRoom = $derived.by(() => {
    const all = designsOf(designer.data);
    return all.designs.length + all.others.length >= MAX_DESIGNS;
  });
  const input = $derived(screenInput(inputChoice === 'auto' ? null : inputChoice, coarse));
  const context = $derived(followPage(telemetry.context, telemetry.frame?.snapshot));
  const shape = $derived(shapeOf(box.w, box.h));
  // Nothing was ever picked here and there is none of your own: Cockpits has them all.
  const nothing = $derived(designer.loaded && !design && !gone);
  $effect(() => {
    if (nothing) untrack(() => app.go('tele-screens'));
  });

  // Full window: a modal dialog (bits-ui): focus kept inside and starting on the way out, the
  // page behind inert and not scrolling, Escape leaves, focus back on "Full window".
  let fullBtn = $state<HTMLButtonElement | null>(null);

  function pick(id: string) {
    chosen = id;
    showInView(id);
  }
  /** A copy of your own, kept at once and shown; the Designer edits it. */
  async function copy(d: Design) {
    const mine = inTheme(duplicateDesign(d, freshId('design', designer.designs.map((x) => x.id)), copyName(d.name, designer.designs.map((x) => x.name))), theme, designer.looks);
    try {
      await designer.change((l) => putDesign(l, mine));
      pick(mine.id);
      toast('success', `${mine.name} is yours`, 'Edit in the Designer changes it.');
    } catch (e) {
      toast('error', 'Not copied', toContractError(e).message);
    }
  }
  function setTheme(v: string | null) {
    theme = v;
    writeTheme('main', v);
  }
  const places = viewPlaces('main');
  function setInput(v: string) {
    inputChoice = v;
    write(VIEW_INPUT_KEY('main'), v === 'auto' ? null : v);
  }
</script>

{#if !designer.loaded}
  <p class="text-muted-foreground text-[13px]">Reading your designs…</p>
{:else if !design}
  <div class="grid justify-items-start gap-3">
    <DesignerFileNotice />
    {#if gone}<p class="text-[14px]" role="status" data-screen-missing><span class="font-semibold">{gone}.</span> Its pack was removed or switched off (Settings > Add-ons > Packs).</p>{/if}
    <Button variant="outline" onclick={() => app.go('tele-screens')}><ArrowLeft aria-hidden="true" /> Back to Cockpits</Button>
  </div>
{:else}
  <div class="dz grid gap-3">
    <div class="flex flex-wrap items-end gap-3">
      <Button variant="outline" onclick={() => app.go('tele-screens')}><ArrowLeft aria-hidden="true" /> Back to Cockpits</Button>
      <div class="grid gap-1">
        <label for="{uid}-d" class="text-[12px] font-medium">Cockpit</label>
        <select id="{uid}-d" class="border-input bg-background h-8 rounded-md border px-2 text-[13px]" value={gone ? '' : design.id} onchange={(e) => pick(e.currentTarget.value)}>
          {#if gone}<option value="">{gone}</option>{/if}
          {#if designer.designs.length}
            <optgroup label="Yours">{#each designer.designs as d (d.id)}<option value={d.id}>{d.name}</option>{/each}</optgroup>
          {/if}
          <optgroup label="Ready-made">{#each readyDesigns(design.id) as b (b.design.id)}<option value={b.design.id}>{b.design.name}</option>{/each}</optgroup>
          {#each packs as g (groupKey(g))}<optgroup label={groupLabel(g)}>{#each g.items.filter((it) => it.screen) as it (it.ref)}<option value={it.ref}>{it.name}</option>{/each}</optgroup>{/each}
        </select>
      </div>
      <div class="grid gap-1">
        <span class="text-[12px] font-medium">Theme</span>
        <ThemePicker label="Theme of this window" own="Its own look" value={theme} onchange={setTheme} />
      </div>
      <div class="grid gap-1">
        <span class="text-[12px] font-medium">This window is</span>
        <Segmented ariaLabel="Input of this window" size="sm" value={inputChoice} onchange={setInput} options={[{ id: 'auto', label: `Automatic (${coarse ? 'touch' : 'pointer'})` }, { id: 'touch', label: 'Touch' }, { id: 'pointer', label: 'Pointer' }, { id: 'view', label: 'View only' }]} />
      </div>
      <!-- One switch for this window's cockpits: here and on the Live telemetry page. -->
      <SwitchRow id="{uid}-places" size="sm" label="Place and destination" hint="Only on this PC's own windows. Never on a stream, a phone or the relay." checked={places.on} onchange={(on) => void places.set(on)} />
      <Button variant="outline" bind:ref={fullBtn} disabled={!!gone} onclick={() => (full = true)}><Maximize aria-hidden="true" /> Full window</Button>
      <OpenOn {design} {theme} size="default" disabled={!!gone} />
      {#if readyMade}
        <Button variant="ghost" disabled={noRoom} onclick={() => void copy(design)}><Copy aria-hidden="true" /> Duplicate to change it</Button>
      {:else}
        <Button variant="ghost" onclick={() => app.go('tele-designer')}><PencilRuler aria-hidden="true" /> Edit in the Designer</Button>
      {/if}
    </div>
    <LogWatchNotice ids={signalIds} />
    <p class="text-muted-foreground text-[12px]" aria-live="polite">
      {shape ? `${SHAPE_LABEL[shape]} here` : ''}{shape && !design.pages.some((p) => p.forms[shape]) ? ': automatic, reflowed from the nearest arrangement' : ''}.
      {input === 'view' ? 'View only: buttons show their state and press nothing.' : 'Buttons press through Allow game actions, as everywhere.'}
    </p>
    <div bind:this={frameEl} class="dz-frame h-[min(70dvh,720px)]" bind:clientWidth={box.w} bind:clientHeight={box.h}>
      {#if gone}
        <div class="grid h-full place-content-center gap-1 p-4 text-center text-[13px]" role="status" data-screen-missing>
          <p class="font-semibold">{gone}</p>
          <p class="text-muted-foreground">Its pack was removed or switched off (Settings > Add-ons > Packs). Pick another cockpit above.</p>
        </div>
      {:else if !full}{#key design.id}<DesignViewer {design} {theme} win="main" {input} {context} />{/key}{/if}
    </div>
    <Dialog.Root bind:open={full}>
      <Dialog.Content
        showCloseButton={false}
        class="top-0 left-0 z-50 grid h-dvh max-h-none w-screen max-w-none translate-x-0 translate-y-0 gap-0 rounded-none bg-black p-0 ring-0 sm:max-w-none"
        aria-label="{design.name}, full window"
        onCloseAutoFocus={(e) => {
          e.preventDefault();
          fullBtn?.focus();
        }}
      >
        <Dialog.Title class="sr-only">{design.name}, full window</Dialog.Title>
        {#key design.id}
          <DesignViewer {design} {theme} win="main" {input} {context}>
            {#snippet bar()}
              <Dialog.Close>
                {#snippet child({ props })}<Button {...props} size="sm" variant="secondary" aria-keyshortcuts="Escape"><Minimize aria-hidden="true" /> Leave full window</Button>{/snippet}
              </Dialog.Close>
            {/snippet}
          </DesignViewer>
        {/key}
        <!-- The app's toasts are behind this dialog. -->
        <AlertNow fire={telemetryAlerts.fire} />
      </Dialog.Content>
    </Dialog.Root>
  </div>
{/if}

<PressConfirm />
