<script lang="ts">
  /**
   * Cockpit > Cockpit view (docs/plans/specs/v2-panel-designer.md 5.4): one of your screen
   * designs live in this window, or full window (Escape leaves it), and the same design on the
   * telemetry display window ("Show on the display window": the display draws it in place of its
   * classic pages until "Classic pages" is chosen; both windows share the choice through
   * localStorage, no new Rust command). This window's input kind is set here (Automatic: a coarse
   * pointer is touch), never stored in the design. The stream runs while the page is open, as on
   * Live telemetry.
   */
  import Maximize from '@lucide/svelte/icons/maximize';
  import Minimize from '@lucide/svelte/icons/minimize';
  import MonitorUp from '@lucide/svelte/icons/monitor-up';
  import PencilRuler from '@lucide/svelte/icons/pencil-ruler';
  import { Button } from '@/components/ui/button';
  import * as Dialog from '@/components/ui/dialog';
  import Segmented from '@/components/common/Segmented.svelte';
  import DesignViewer from '@/components/designer/DesignViewer.svelte';
  import DesignerFileNotice from '@/components/designer/DesignerFileNotice.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { missingScreen, showInView, showOnDisplay } from '@/lib/designer/show';
  import { packGroups } from '@/lib/designer/packItems';
  import { SHAPE_LABEL } from '@/lib/designer/designs';
  import { shapeOf } from '@/lib/designer/shapes';
  import { VIEW_DESIGN_KEY, VIEW_INPUT_KEY, parseInputChoice, pickDesign, screenInput } from '@/lib/designer/viewer';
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
  let onDisplay = $state(read(VIEW_DESIGN_KEY('display')));
  let displayInput = $state<string>(parseInputChoice(read(VIEW_INPUT_KEY('display'))) ?? 'auto');
  let full = $state(false);
  let box = $state({ w: 0, h: 0 });
  const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
  const design = $derived(pickDesign(designer.shown, chosen));
  /** The chosen screen is a pack's and the pack is gone or switched off: its place says so. */
  const gone = $derived(missingScreen('main', chosen));
  const packs = $derived(packGroups(designer.packItems, 'screen'));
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
  function setInput(v: string) {
    inputChoice = v;
    write(VIEW_INPUT_KEY('main'), v === 'auto' ? null : v);
  }
  async function toDisplay() {
    if (!design) return;
    onDisplay = design.id;
    await showOnDisplay(design);
  }
  function classicOnDisplay() {
    write(VIEW_DESIGN_KEY('display'), null);
    onDisplay = null;
    toast('info', 'The display window shows its classic pages again');
  }
  function onStorage(e: StorageEvent) {
    if (e.key === VIEW_DESIGN_KEY('display')) onDisplay = e.newValue;
  }
</script>

<svelte:window onstorage={onStorage} />

{#if !designer.loaded}
  <p class="text-muted-foreground text-[13px]">Reading your designs…</p>
{:else if !design}
  <div class="grid max-w-[60ch] gap-3">
    <DesignerFileNotice />
    {#if gone}<p class="text-[14px]" role="status" data-screen-missing><span class="font-semibold">{gone}.</span> Its pack was removed or switched off (Settings > Add-ons > Packs).</p>{/if}
    <p class="text-[14px]">{designer.data.state === 'newer' || designer.data.state === 'damaged' ? 'No screen design can be shown.' : 'No screen design yet.'} Make one in the Designer: pick the screen it is for, then place panels on its pages.</p>
    <div><Button onclick={() => app.go('tele-designer')}><PencilRuler aria-hidden="true" /> Open the Designer</Button></div>
  </div>
{:else}
  <div class="dz grid gap-3">
    <div class="flex flex-wrap items-end gap-3">
      <div class="grid gap-1">
        <label for="{uid}-d" class="text-[12px] font-medium">Design</label>
        <select id="{uid}-d" class="border-input bg-background h-8 rounded-md border px-2 text-[13px]" value={gone ? '' : design.id} onchange={(e) => pick(e.currentTarget.value)}>
          {#if gone}<option value="">{gone}</option>{/if}
          {#each designer.designs as d (d.id)}<option value={d.id}>{d.name}</option>{/each}
          {#each packs as g (g.pack + g.local)}<optgroup label="Pack: {g.name}">{#each g.items.filter((it) => it.screen) as it (it.ref)}<option value={it.ref}>{it.name}</option>{/each}</optgroup>{/each}
        </select>
      </div>
      <div class="grid gap-1">
        <span class="text-[12px] font-medium">This screen is</span>
        <Segmented ariaLabel="Input of this screen" size="sm" value={inputChoice} onchange={setInput} options={[{ id: 'auto', label: `Automatic (${coarse ? 'touch' : 'pointer'})` }, { id: 'touch', label: 'Touch' }, { id: 'pointer', label: 'Pointer' }, { id: 'view', label: 'View only' }]} />
      </div>
      <Button variant="outline" bind:ref={fullBtn} disabled={!!gone} onclick={() => (full = true)}><Maximize aria-hidden="true" /> Full window</Button>
      <Button variant="outline" disabled={displayWin.busy || !!gone} onclick={() => void toDisplay()}><MonitorUp aria-hidden="true" /> Show on the display window</Button>
      {#if onDisplay}
        <div class="grid gap-1">
          <span class="text-[12px] font-medium">The display window is</span>
          <Segmented ariaLabel="Input of the display window" size="sm" value={displayInput} onchange={(v) => ((displayInput = v), write(VIEW_INPUT_KEY('display'), v === 'auto' ? null : v))} options={[{ id: 'auto', label: 'Automatic' }, { id: 'touch', label: 'Touch' }, { id: 'pointer', label: 'Pointer' }, { id: 'view', label: 'View only' }]} />
        </div>
        <Button variant="ghost" onclick={classicOnDisplay}>Classic pages on the display</Button>
      {/if}
      <Button variant="ghost" onclick={() => app.go('tele-designer')}><PencilRuler aria-hidden="true" /> Edit in the Designer</Button>
    </div>
    <p class="text-muted-foreground text-[12px]" aria-live="polite">
      {shape ? `${SHAPE_LABEL[shape]} here` : ''}{shape && !design.pages.some((p) => p.forms[shape]) ? ': automatic, reflowed from the nearest arrangement' : ''}.
      {input === 'view' ? 'View only: buttons show their state and press nothing.' : 'Buttons press through Allow game actions, as everywhere.'}
      {onDisplay ? ` The display window shows ${designer.shown.find((d) => d.id === onDisplay)?.name ?? missingScreen('display', onDisplay) ?? 'a design'}.` : ''}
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
      </Dialog.Content>
    </Dialog.Root>
  </div>
{/if}

<PressConfirm />
