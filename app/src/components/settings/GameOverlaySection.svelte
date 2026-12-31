<script lang="ts">
  /**
   * Overlays & screens > Game overlay (docs/plans/specs/game-overlay.md): one of the player's overlays over the
   * running game. Top to bottom: the switch with what is happening now in its row, Preview and Hide;
   * the overlay; the KWin rule where the desktop needs one; where it shows; what it shows; the
   * command to bind to a key. Long notes sit behind "How this works". Every change saves at once through the one store (`gameOverlay`).
   *
   * Nothing here writes a desktop setting but the rule card's own two buttons.
   */
  import { onMount } from 'svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import SetupLink from '@/components/common/SetupLink.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ArrangeButton from '@/components/designer/ArrangeButton.svelte';
  import ScreenFit from './ScreenFit.svelte';
  import OverlayCard from '@/components/designer/OverlayCard.svelte';
  import '@/components/designer/designer.css';
  import { toContractError } from '@/lib/contract/client';
  import { telemetryApi, type DisplayMonitor } from '@/lib/contract/telemetry';
  import { BUILTIN_PANELS } from '@/lib/designer/builtins/index';
  import { BUILTIN_OVERLAYS } from '@/lib/designer/builtins/overlays';
  import { gate, overlayNeeds } from '@/lib/designer/partConditions';
  import { partNeeds } from '@/lib/stores/partNeeds.svelte';
  import { copyName } from '@/lib/designer/editor';
  import { putOverlayDesign } from '@/lib/designer/layouts';
  import { MAX_OVERLAYS, freeOverlaySlot, type OverlayDesign, type OverlaySlot } from '@/lib/designer/overlayDesigns';
  import { designer } from '@/lib/designer/store.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { monitorName as nameOfMonitor } from '@/lib/display';
  import { chosenMonitor, desktopLine, gameOverlayLine, gameScreen, monitorOptions, pickMonitor, type StatusStep } from '@/lib/gameOverlayCard';
  import { onWindows } from '@/lib/platform';
  import { app } from '@/lib/stores/app.svelte';
  import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';
  import { cn } from '@/lib/utils';

  gameOverlay.ensure();
  designer.ensure();

  let monitors = $state.raw<readonly DisplayMonitor[]>([]);
  let canPlace = $state(true);
  async function look() {
    void gameOverlay.read();
    try {
      const m = await telemetryApi.displayMonitors();
      monitors = Array.isArray(m?.monitors) ? m.monitors : [];
      canPlace = !!m?.can_place;
    } catch {
      /* the list stays as it was */
    }
  }
  // Coming back from a package manager or the display settings: both are asked again.
  onMount(() => {
    void look();
    window.addEventListener('focus', look);
    return () => window.removeEventListener('focus', look);
  });

  const s = $derived(gameOverlay.status);
  const p = $derived(s?.prefs ?? null);
  const chosen = $derived(designer.overlays.find((d) => d.id === p?.design) ?? null);
  const at = $derived(p ? chosenMonitor(p, monitors) : null);
  const nameAt = (i: number) => (monitors[i] ? nameOfMonitor(monitors[i], i) : null);
  const monitorName = $derived(nameAt(at ?? monitors.findIndex((m) => m.primary)));
  const line = $derived(s ? gameOverlayLine(s, { design: (s.arrange ? designer.overlays.find((d) => d.id === s.arrange?.slot) : chosen)?.name ?? null, monitor: monitorName }) : null);
  const mon = $derived(p ? monitorOptions(p, monitors, canPlace) : null);
  /** The monitor it shows on, the main one while the chosen one is not connected. */
  const screenSize = $derived.by(() => {
    const m = at !== null ? monitors[at] : monitors.find((x) => x.primary);
    return m ? { w: m.width, h: m.height } : null;
  });
  /** The monitor it shows on in its own pixels: a new overlay's canvas. */
  const screenPixels = $derived(gameScreen(p, monitors));
  let making = $state(false);
  /** New overlay on screen: an empty one, built over the game at once. */
  async function buildNew() {
    making = true;
    try {
      if (!(await gameOverlay.buildNew(screenPixels))) toast('error', 'Not built on screen', gameOverlay.error);
    } finally {
      making = false;
    }
  }
  const full = $derived(freeOverlaySlot(designer.data.overlayDesigns, designer.data.unread.overlayDesigns) === null);
  void partNeeds.ensure();
  /** The ready-made overlays whose parts can work now (lib/designer/partConditions.ts). */
  const ready = $derived(gate(BUILTIN_OVERLAYS, (b) => overlayNeeds(b.design, (r) => BUILTIN_PANELS[r]), partNeeds.met, 'overlays'));

  const STEPS: Record<StatusStep, { label: string; run: () => void }> = {
    retry: { label: 'Try again', run: () => void gameOverlay.retry() },
    check: { label: 'Check again', run: () => void gameOverlay.read() },
    show: { label: 'Show again', run: () => void gameOverlay.hide(false) },
  };

  // The sliders: shown while dragging, saved on release.
  let scale = $state<number | null>(null);
  let opacity = $state<number | null>(null);
  const percent = (v: number) => Math.round(v * 100);

  /** A ready-made one becomes the player's own copy, and is the one that shows. */
  let addError = $state<string | null>(null);
  async function useReadyMade(d: OverlayDesign) {
    addError = null;
    let slot: OverlaySlot | null = null;
    try {
      await designer.change((l) => {
        slot = freeOverlaySlot(l.overlayDesigns ?? {}, designer.data.unread.overlayDesigns);
        if (!slot) throw new Error(`You have ${MAX_OVERLAYS} overlays: delete one to add another.`);
        const names = designer.overlays.map((x) => x.name);
        return putOverlayDesign(l, slot, { ...structuredClone(d), name: names.includes(d.name) ? copyName(d.name, names) : d.name });
      });
      if (slot) await gameOverlay.set({ design: slot });
    } catch (e) {
      addError = e instanceof Error && !('code' in e) ? e.message : toContractError(e).message;
    }
  }
  function edit(slot: string) {
    designer.editNext = slot;
    app.go('tele-designer');
  }

  let copied = $state(false);
  let copyFailed = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => () => clearTimeout(copyTimer));
  async function copyCommand(text: string) {
    copyFailed = false;
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      copyFailed = true;
      return;
    }
    copied = true;
    clearTimeout(copyTimer);
    copyTimer = setTimeout(() => (copied = false), 2000);
  }

  const ROW = 'pointer-coarse:min-h-11';
  const uid = $props.id();
</script>

{#snippet slider(id: string, label: string, min: number, max: number, value: number, drag: (v: number | null) => void, save: (v: number) => void)}
  <div class="grid grid-cols-[6rem_minmax(0,1fr)_3.5rem] items-center gap-x-3 pointer-coarse:min-h-11">
    <label for={id} class="font-medium">{label}</label>
    <input
      {id}
      type="range"
      class="accent-primary h-2 min-w-0 cursor-pointer pointer-coarse:h-11"
      {min}
      {max}
      step="5"
      {value}
      aria-valuetext="{value} percent"
      oninput={(e) => drag(Number(e.currentTarget.value))}
      onchange={(e) => {
        drag(null);
        save(Number(e.currentTarget.value) / 100);
      }}
    />
    <span class="mono text-right" aria-hidden="true">{value}%</span>
  </div>
{/snippet}

{#if s && p && line && mon}
  <Card.Root id="game-overlay" aria-labelledby="page-title">
    <Card.Content class="grid gap-3 text-[12.5px]">
      <SwitchRow
        id="game-overlay-on"
        label="Show over the game"
        hint="One of your overlays on top of the running game. See-through; clicks and keys go to the game."
        checked={p.enabled}
        onchange={(on) => void gameOverlay.set({ enabled: on })}
      >
        <!-- UI redesign: the state sits in the switch's row. -->
        <div class="flex max-w-[55%] min-w-0 flex-wrap items-center justify-end gap-x-2 gap-y-1 text-right" role="status" data-game-overlay-status={s.reason ?? s.state}>
          <ToneBadge tone={line.tone} label={line.label} />
          <span class="min-w-0 [overflow-wrap:anywhere]">{line.text}</span>
        </div>
      </SwitchRow>
      <div class="flex flex-wrap items-center gap-2">
        {#if line.step}{const step = $derived(STEPS[line.step])}<Button size="sm" class={ROW} onclick={step.run}>{#if line.step === 'show'}<Eye aria-hidden="true" />{:else}<RotateCw aria-hidden="true" />{/if} {step.label}</Button>{/if}
        <Button size="sm" variant="outline" class={ROW} disabled={!p.design || !!s.arrange} title={!p.design ? 'Pick an overlay first' : s.arrange ? 'Not while you arrange an overlay' : undefined} onclick={() => void gameOverlay.preview()}><Eye aria-hidden="true" /> {s.state === 'preview' ? 'Preview again' : 'Preview for 20 s'}</Button>
        {#if (s.state === 'shown' || s.state === 'preview' || s.reason === 'nothing-to-show') && s.reason !== 'hidden'}
          <Button size="sm" variant="outline" class={ROW} onclick={() => void gameOverlay.hide(true)}><EyeOff aria-hidden="true" /> {s.state === 'preview' ? 'End preview' : 'Hide now'}</Button>
        {/if}
        {#if s.arrange && s.arrange.slot !== p.design}
          <ArrangeButton slot={s.arrange.slot} name="the other overlay" class={ROW} />
        {:else if p.design}
          <ArrangeButton slot={p.design} name={chosen?.name ?? 'the overlay'} class={ROW} />
        {/if}
      </div>
      {#if gameOverlay.error && !s.arrange}<p class="text-destructive" role="alert">{gameOverlay.error}</p>{/if}
      <SetupLink only="gameOverlay" />
      {#if s.monitor_missing}<p class="text-warning" role="status">The monitor you chose is not connected, so the main one is used until it is back.</p>{/if}
      <!-- UI redesign: the explanation is one click away, so the switch and its state come first. -->
      <details class="group">
        <summary class="text-muted-foreground hover:text-foreground w-fit cursor-pointer rounded-sm">How this works</summary>
        <div class="mt-2 grid gap-1.5">
          <p class="text-muted-foreground">The overlay takes no click and no key: everything goes on to the game, but for the time you arrange it. Nothing is put into the game or read from its memory or picture.</p>
          <p class="text-muted-foreground">A screen capture of this monitor shows this window, teammates and CrimeStat included. A game capture does not.{onWindows ? ' Run the game in borderless: exclusive full screen may cover this window.' : ''}</p>
        </div>
      </details>
    </Card.Content>
  </Card.Root>

  <Card.Root aria-labelledby="{uid}-which">
    <Card.Header>
      <Card.Title id="{uid}-which">Which overlay</Card.Title>
      <Card.Description>Yours from Designer > Overlays. Here an overlay makes no sound, and its buttons only show their state.</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-3 text-[12.5px]">
      {#if designer.overlays.length}
        <ul class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,290px),1fr))] gap-3" aria-label="Your overlays">
          {#each designer.overlays as d (d.id)}
            <OverlayCard design={d}>
              <div class="flex flex-wrap items-center gap-2">
                {#if d.id === p.design}
                  <ToneBadge tone="success" label="Chosen" />
                {:else}
                  <Button size="sm" class={ROW} aria-label="Use {d.name}" onclick={() => void gameOverlay.set({ design: d.id })}>Use this</Button>
                {/if}
                <Button size="sm" variant="ghost" class={ROW} aria-label="Edit {d.name}" onclick={() => edit(d.id)}><Pencil aria-hidden="true" /> Edit</Button>
              </div>
            </OverlayCard>
          {/each}
        </ul>
      {:else if designer.loaded}
        <p>You have no overlay of your own yet. Use a ready-made one: it becomes yours to change.</p>
      {/if}
      <details class="group" open={designer.loaded && !designer.overlays.length}>
        <summary class="text-primary focus-visible:ring-ring/60 w-fit cursor-pointer rounded-sm outline-none focus-visible:ring-2 pointer-coarse:min-h-11">Ready-made overlays ({ready.offered.length})</summary>
        <!-- What "Use this" does (useReadyMade): a copy goes to your overlays and becomes the one shown. -->
        <p id="{uid}-use-copy" class="text-muted-foreground mt-2">Use this adds a copy to your overlays, yours to change, and picks it to show over the game.</p>
        <ul class="mt-3 grid grid-cols-[repeat(auto-fill,minmax(min(100%,290px),1fr))] gap-3" aria-label="Ready-made overlays">
          {#each ready.offered as b (b.design.id)}
            <OverlayCard design={b.design} about={b.about} sample={b.sample} alerts={b.alerts}>
              <div><Button size="sm" variant="outline" class={ROW} aria-label="Use {b.design.name}" aria-describedby="{uid}-use-copy" disabled={full} onclick={() => void useReadyMade(b.design)}><Copy aria-hidden="true" /> Use this</Button></div>
            </OverlayCard>
          {/each}
        </ul>
        {#each ready.foot as line (line)}<p class="text-muted-foreground mt-2" data-ready-foot>{line}</p>{/each}
        {#if full}<p class="text-muted-foreground mt-2">You have {MAX_OVERLAYS} overlays: delete one in the Designer to add another.</p>{/if}
      </details>
      <div class="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="outline" class={ROW} disabled={full || making || !!s.arrange} title={full ? `You have ${MAX_OVERLAYS} overlays: delete one in the Designer first` : s.arrange ? 'Not while you build an overlay on screen' : "An empty overlay of this monitor's shape, built over the game"} onclick={() => void buildNew()}><Plus aria-hidden="true" /> New overlay on screen</Button>
        <span class="text-muted-foreground">Starts empty, with the parts drawer open over the game.</span>
      </div>
      {#if addError}<p class="text-destructive" role="alert">{addError}</p>{/if}
    </Card.Content>
  </Card.Root>

  {#if s.rule_installed !== null}
    <Card.Root aria-labelledby="{uid}-rule">
      <Card.Header>
        <Card.Title id="{uid}-rule">Let KWin keep it on top</Card.Title>
        <Card.Description>{desktopLine(s.route)} Installing gtk-layer-shell is the other way, and changes no desktop setting.</Card.Description>
      </Card.Header>
      <Card.Content class="grid gap-3 text-[12.5px]">
        <div class="flex flex-wrap items-center gap-3">
          {#if s.rule_installed}
            <ToneBadge tone="success" label="Added" />
            <Button size="sm" variant="outline" class={ROW} onclick={() => void gameOverlay.rule(false)}>Remove the rule</Button>
          {:else}
            <Button size="sm" class={ROW} onclick={() => void gameOverlay.rule(true)}>Add the rule</Button>
          {/if}
        </div>
        <details class="group">
          <summary class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 w-fit cursor-pointer rounded-sm outline-none focus-visible:ring-2 pointer-coarse:min-h-11">How this works</summary>
          <p class="text-muted-foreground mt-2">Adds one rule, <span class="mono">starorg-codex-overlay</span>, to your KWin window rules and its name to their order, then asks KWin to read them. KWin tidies that file when it reads it and drops rules that force nothing. Nothing is added unless you press the button. Once it is there, the app keeps the place and size in it right when you change the monitor, the size or the overlay. <b>Remove</b> takes ours out again.</p>
        </details>
      </Card.Content>
    </Card.Root>
  {/if}

  <Card.Root aria-labelledby="{uid}-where">
    <Card.Header>
      <Card.Title id="{uid}-where">Where it shows</Card.Title>
      <Card.Description>The overlay is made as large as fits the monitor. Its shape is kept: nothing is stretched.</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-3 text-[12.5px]">
      <div class="grid grid-cols-[6rem_minmax(0,1fr)] items-center gap-x-3">
        <label for="{uid}-monitor" class="font-medium">Monitor</label>
        <SelectField
          id="{uid}-monitor"
          ariaLabel="Monitor"
          class={cn('w-full max-w-96 min-w-0', ROW)}
          options={mon.options}
          value={mon.value}
          onchange={(id) => {
            const to = pickMonitor(id, monitors);
            if (to) void gameOverlay.set(to);
          }}
        />
      </div>
      {@render slider(`${uid}-scale`, 'Size', 25, 200, scale ?? percent(p.scale), (v) => (scale = v), (v) => void gameOverlay.set({ scale: v }))}
      {@render slider(`${uid}-opacity`, 'Opacity', 20, 100, opacity ?? percent(p.opacity), (v) => (opacity = v), (v) => void gameOverlay.set({ opacity: v }))}
      <div class="bg-border my-1 h-px" aria-hidden="true"></div>
      <ScreenFit
        fit={p.fit}
        anchor={p.anchor}
        scale={p.scale}
        monitor={screenSize}
        canvas={chosen ? { w: chosen.w, h: chosen.h } : null}
        parts={chosen?.pages[0]?.parts ?? []}
        onfit={(fit) => void gameOverlay.set({ fit })}
        onanchor={(anchor) => void gameOverlay.set({ anchor })}
      />
    </Card.Content>
  </Card.Root>

  <Card.Root aria-labelledby="{uid}-what">
    <Card.Header><Card.Title id="{uid}-what">What it may show, and when</Card.Title></Card.Header>
    <Card.Content class="grid gap-2 text-[12.5px]">
      <SwitchRow id="game-overlay-crimestat" label="CrimeStat" hint="Off by default. This switch counts here, not the one of the overlay, which is for your stream." checked={p.crime_stat} onchange={(on) => void gameOverlay.set({ crime_stat: on })} />
      {#if s.can_front}
        <SwitchRow id="game-overlay-front" label="Only while the game is in front" hint="It goes a moment after you switch to another window, on any monitor, and comes back with the game." checked={p.front_only} onchange={(on) => void gameOverlay.set({ front_only: on })} />
      {:else}
        <p class="text-muted-foreground">Cannot tell on this desktop which window is in front; the overlay stays visible while the game runs.</p>
      {/if}
      {#if !partNeeds.met.absent?.includes('relay')}<p class="text-muted-foreground">Party, fleet, target and help parts show your teammates here, as this is your own screen. They never go to OBS, a phone or a file from this window.</p>{/if}
    </Card.Content>
  </Card.Root>

  <Card.Root aria-labelledby="{uid}-key">
    <Card.Header>
      <Card.Title id="{uid}-key">Show and hide it with a key</Card.Title>
      <Card.Description>The app grabs no key of its own. Bind this command to a shortcut of your desktop, or to a Stream Deck key that runs a program.</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-2 text-[12.5px]">
      <div class="flex flex-wrap items-center gap-2">
        <code class="mono bg-muted/50 min-w-0 flex-1 basis-64 rounded-md border px-2 py-1.5 select-all [overflow-wrap:anywhere]">{s.command}</code>
        <Button size="sm" variant="outline" class={ROW} onclick={() => void copyCommand(s.command)}>{copied ? 'Copied' : 'Copy'}</Button>
      </div>
      <span class="sr-only" role="status">{copied ? 'Command copied' : ''}</span>
      {#if copyFailed}<p class="text-destructive" role="alert">Could not copy; select the text and copy it yourself.</p>{/if}
      <p class="text-muted-foreground"><span class="mono">show</span> or <span class="mono">hide</span> instead of <span class="mono">toggle</span> does only that. It works while the game runs and the switch above is on; it never turns the overlay on.</p>
      {#if !onWindows}<p class="text-muted-foreground">On KDE: System Settings > Keyboard > Shortcuts > Add New > Command. {s.route === 'layer-shell' ? desktopLine(s.route) : ''}</p>{/if}
    </Card.Content>
  </Card.Root>
{/if}
