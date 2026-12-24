<script lang="ts">
  /**
   * Cockpit > Cockpit view (docs/plans/specs/v2-panel-designer.md 5.4): one of your screen
   * designs live in this window, or full window (Escape leaves it), and the same design on the
   * telemetry display windows ("Show on the display window": the display draws it in place of its
   * classic pages until "Classic pages" is chosen; both windows share the choice through
   * localStorage, no new Rust command). This window's input kind is set here (Automatic: a coarse
   * pointer is touch), never stored in the design. The stream runs while the page is open, as on
   * Live telemetry.
   */
  import Maximize from '@lucide/svelte/icons/maximize';
  import Minimize from '@lucide/svelte/icons/minimize';
  import Copy from '@lucide/svelte/icons/copy';
  import LayoutDashboard from '@lucide/svelte/icons/layout-dashboard';
  import PencilRuler from '@lucide/svelte/icons/pencil-ruler';
  import { Button } from '@/components/ui/button';
  import * as Dialog from '@/components/ui/dialog';
  import Segmented from '@/components/common/Segmented.svelte';
  import DesignViewer from '@/components/designer/DesignViewer.svelte';
  import ReadyMade from '@/components/designer/ReadyMade.svelte';
  import DesignerFileNotice from '@/components/designer/DesignerFileNotice.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { missingScreen, showInView } from '@/lib/designer/show';
  import { packGroups } from '@/lib/designer/packItems';
  import { MAX_DESIGNS, SHAPE_LABEL, duplicateDesign, type Design } from '@/lib/designer/designs';
  import { BUILTIN_DESIGNS, builtinDesignOf } from '@/lib/designer/builtins/designs';
  import { copyName, freshId } from '@/lib/designer/editor';
  import { designsOf, putDesign } from '@/lib/designer/layouts';
  import { toContractError } from '@/lib/contract/client';
  import { signalsOf } from '@/lib/designer/panel';
  import AlertNow from '@/components/telemetry/AlertNow.svelte';
  import LogWatchNotice from '@/components/telemetry/LogWatchNotice.svelte';
  import { shapeOf } from '@/lib/designer/shapes';
  import { VIEW_DESIGN_KEY, VIEW_INPUT_KEY, parseInputChoice, pickDesign, screenInput, panelFor, viewWin } from '@/lib/designer/viewer';
  import ShowOnDisplay from '@/components/telemetry/displays/ShowOnDisplay.svelte';
  import { DISPLAY_SLOTS, displayName, type DisplaySlot } from '@/lib/display';
  import { displays } from '@/lib/stores/displays.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import { followPage } from '@/lib/followPage';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { createTelemetryView } from '@/lib/stores/telemetryView.svelte';
  import { onDestroy, untrack } from 'svelte';
  import PressConfirm from '@/components/telemetry/controls/PressConfirm.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import { localPad, mainReady } from '@/lib/actionsPad';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import '@/components/designer/designer.css';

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
  $effect(() => displayWin.watch());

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
  let chosen = $state(read(VIEW_DESIGN_KEY('main')));
  let inputChoice = $state<string>(parseInputChoice(read(VIEW_INPUT_KEY('main'))) ?? 'auto');
  /** The displays that show a design: the open ones, or the first with none open. */
  const withDesign = $derived((displayWin.open ? displayWin.openSlots : [DISPLAY_SLOTS[0]]).filter((s) => displays.shows[s]));
  /** Named by number once there is more than one to tell apart. */
  const numbered = $derived(displayWin.openSlots.length > 1 || withDesign.some((s) => s > 1));
  const readInput = (s: DisplaySlot): string => parseInputChoice(read(VIEW_INPUT_KEY(viewWin(s)))) ?? 'auto';
  let displayInputs = $state<Record<DisplaySlot, string>>({ 1: readInput(1), 2: readInput(2), 3: readInput(3) });
  let full = $state(false);
  /** The ready-made list in place of the design (its own button; always with no design to show). */
  let browse = $state(false);
  let box = $state({ w: 0, h: 0 });
  const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
  const design = $derived(pickDesign(designer.shown, chosen));
  /** The chosen screen is a pack's and the pack is gone or switched off: its place says so. */
  const gone = $derived(missingScreen('main', chosen));
  const packs = $derived(packGroups(designer.packItems, 'screen'));
  /** The signals of every panel on it (for the log watches it needs). */
  const signalIds = $derived(
    design ? design.pages.flatMap((p) => p.panels.flatMap((x) => {
      const panel = panelFor(x.panel, designer.panels);
      return panel ? signalsOf(panel) : [];
    })) : [],
  );
  const readyMade = $derived(!!design && !!builtinDesignOf(design.id) && !designer.designs.some((d) => d.id === design.id));
  const noRoom = $derived.by(() => {
    const all = designsOf(designer.data);
    return all.designs.length + all.others.length >= MAX_DESIGNS;
  });
  const input = $derived(screenInput(inputChoice === 'auto' ? null : inputChoice, coarse));
  const context = $derived(followPage(telemetry.context, telemetry.frame?.snapshot));
  const shape = $derived(shapeOf(box.w, box.h));

  // Full window: a modal dialog (bits-ui): focus kept inside and starting on the way out, the
  // page behind inert and not scrolling, Escape leaves, focus back on "Full window".
  let fullBtn = $state<HTMLButtonElement | null>(null);

  function pick(id: string) {
    chosen = id;
    showInView(id);
  }
  /** A copy of your own, kept at once and shown; the Designer edits it. */
  async function copy(d: Design) {
    const mine = duplicateDesign(d, freshId('design', designer.designs.map((x) => x.id)), copyName(d.name, designer.designs.map((x) => x.name)));
    try {
      await designer.change((l) => putDesign(l, mine));
      browse = false;
      pick(mine.id);
      toast('success', `${mine.name} is yours`, 'Edit in the Designer changes it.');
    } catch (e) {
      toast('error', 'Not copied', toContractError(e).message);
    }
  }
  function setInput(v: string) {
    inputChoice = v;
    write(VIEW_INPUT_KEY('main'), v === 'auto' ? null : v);
  }
  function setDisplayInput(s: DisplaySlot, v: string) {
    displayInputs[s] = v;
    write(VIEW_INPUT_KEY(viewWin(s)), v === 'auto' ? null : v);
  }
  function classicOnDisplay(s: DisplaySlot) {
    const name = numbered ? displayName(s) : 'The display window';
    displays.setScreen(s, null);
    toast('info', `${name} shows its classic pages again`);
  }
</script>

{#if !designer.loaded}
  <p class="text-muted-foreground text-[13px]">Reading your designs…</p>
{:else if !design || browse}
  <div class="dz grid gap-4">
    <DesignerFileNotice />
    {#if gone}<p class="text-[14px]" role="status" data-screen-missing><span class="font-semibold">{gone}.</span> Its pack was removed or switched off (Settings > Add-ons > Packs).</p>{/if}
    <div class="flex flex-wrap items-center gap-2">
      <p class="min-w-0 flex-1 text-[14px]">{design ? 'Pick another screen design.' : designer.data.state === 'newer' || designer.data.state === 'damaged' ? 'None of your screen designs can be shown. These always work.' : 'Pick a screen design to start: a second monitor, a touch strip, a tablet or a phone shows it live while you play.'}</p>
      {#if design}<Button variant="outline" onclick={() => (browse = false)}>Back to {design.name}</Button>{/if}
      <Button variant="outline" onclick={() => app.go('tele-designer')}><PencilRuler aria-hidden="true" /> Make your own</Button>
    </div>
    <ReadyMade full={noRoom || designer.data.state === 'newer'} onopen={(d) => ((browse = false), pick(d.id))} onduplicate={(d) => void copy(d)} />
  </div>
{:else}
  <div class="dz grid gap-3">
    <div class="flex flex-wrap items-end gap-3">
      <div class="grid gap-1">
        <label for="{uid}-d" class="text-[12px] font-medium">Design</label>
        <select id="{uid}-d" class="border-input bg-background h-8 rounded-md border px-2 text-[13px]" value={gone ? '' : design.id} onchange={(e) => pick(e.currentTarget.value)}>
          {#if gone}<option value="">{gone}</option>{/if}
          {#if designer.designs.length}
            <optgroup label="Yours">{#each designer.designs as d (d.id)}<option value={d.id}>{d.name}</option>{/each}</optgroup>
          {/if}
          <optgroup label="Ready-made">{#each BUILTIN_DESIGNS as b (b.design.id)}<option value={b.design.id}>{b.design.name}</option>{/each}</optgroup>
          {#each packs as g (g.pack + g.local)}<optgroup label="Pack: {g.name}">{#each g.items.filter((it) => it.screen) as it (it.ref)}<option value={it.ref}>{it.name}</option>{/each}</optgroup>{/each}
        </select>
      </div>
      <div class="grid gap-1">
        <span class="text-[12px] font-medium">This screen is</span>
        <Segmented ariaLabel="Input of this screen" size="sm" value={inputChoice} onchange={setInput} options={[{ id: 'auto', label: `Automatic (${coarse ? 'touch' : 'pointer'})` }, { id: 'touch', label: 'Touch' }, { id: 'pointer', label: 'Pointer' }, { id: 'view', label: 'View only' }]} />
      </div>
      <Button variant="outline" bind:ref={fullBtn} disabled={!!gone} onclick={() => (full = true)}><Maximize aria-hidden="true" /> Full window</Button>
      <ShowOnDisplay {design} label={displayWin.openSlots.length > 1 ? 'Show on a display' : 'Show on the display window'} size="default" disabled={!!gone} />
      {#each withDesign as s (s)}
        <div class="grid gap-1">
          <span class="text-[12px] font-medium">{numbered ? displayName(s) : 'The display window'} is</span>
          <Segmented ariaLabel="Input of {numbered ? displayName(s).toLowerCase() : 'the display window'}" size="sm" value={displayInputs[s]} onchange={(v) => setDisplayInput(s, v)} options={[{ id: 'auto', label: 'Automatic' }, { id: 'touch', label: 'Touch' }, { id: 'pointer', label: 'Pointer' }, { id: 'view', label: 'View only' }]} />
        </div>
        <Button variant="ghost" onclick={() => classicOnDisplay(s)}>Classic pages on {numbered ? displayName(s).toLowerCase() : 'the display'}</Button>
      {/each}
      <Button variant="ghost" onclick={() => (browse = true)}><LayoutDashboard aria-hidden="true" /> All ready-made</Button>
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
      {withDesign.map((s) => ` ${numbered ? displayName(s) : 'The display window'} shows ${displays.screenName(s)}.`).join('')}
    </p>
    <div class="dz-frame h-[min(70dvh,720px)]" bind:clientWidth={box.w} bind:clientHeight={box.h}>
      {#if gone}
        <div class="grid h-full place-content-center gap-1 p-4 text-center text-[13px]" role="status" data-screen-missing>
          <p class="font-semibold">{gone}</p>
          <p class="text-muted-foreground">Its pack was removed or switched off (Settings > Add-ons > Packs). Pick another design above.</p>
        </div>
      {:else if !full}{#key design.id}<DesignViewer {design} win="main" {input} {context} />{/key}{/if}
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
          <DesignViewer {design} win="main" {input} {context}>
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
