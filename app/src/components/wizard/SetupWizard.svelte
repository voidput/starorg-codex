<script lang="ts">
  /**
   * Setup, on first run and any time after (spec 9.4, issue #15; docs/plans/specs/feature-setup.md):
   * what the player wants to use, then only the steps those parts need (features.ts `stepsFor`),
   * Review, and the result. Opened again it starts from what is set up now and changes only what the
   * player changes; opened for one thing (`only`) it goes straight there.
   * Set up makes the changes Review listed (setupApply.ts), the game text last and only when it is
   * part of this setup: without it no channel is asked about, set up or written.
   * Practice: few steps; Back/Next with the reason a step is blocked; review with jump-to-edit;
   * close guard while there are unsaved choices; focus moves to the step heading; the draft resumes.
   * `?wizard=<step>` opens at a step (headless renders) with that step's part ticked, `&want=` ticks
   * others, `&only=` opens it for one thing; earlier steps are filled with defaults.
   */
  import { onMount, tick } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Button } from '@/components/ui/button';
  import * as Dialog from '@/components/ui/dialog';
  import ApplyButton from '@/components/shell/ApplyButton.svelte';
  import StepFeatures from './StepFeatures.svelte';
  import StepInstall from './StepInstall.svelte';
  import StepChannels from './StepChannels.svelte';
  import StepEnhancements from './StepEnhancements.svelte';
  import StepTelemetry from './StepTelemetry.svelte';
  import StepCockpit from './StepCockpit.svelte';
  import StepScreens from './StepScreens.svelte';
  import StepOverlays from './StepOverlays.svelte';
  import StepPrefs from './StepPrefs.svelte';
  import StepStartup from './StepStartup.svelte';
  import StepReview from './StepReview.svelte';
  import StepApply from './StepApply.svelte';
  import { STEP_META, ackBlock, blocker, reviewBlock, clearDraft, defaultPrefs, emptyDraft, ensureChoices, foreignPicked, loadDraft, prefsFrom, request, saveDraft, stepMeta, stepsFor, withPrefs, type Draft, type StepId } from './draft.svelte';
  import { FEATURES, FEATURE_TEXT, FIRST_STEP, active, changes, recommend, setOnly, setWant, type FeatureId, type OnlyId } from './features';
  import { SetupState } from './setupState.svelte';
  import { applyChanges, type Place, type ResultLine } from './setupApply';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import { settingsNav } from '@/lib/settingsNav.svelte';
  import { markSetupDone, markSetupLater, setupDone } from '@/lib/setupDone';
  import type { ApplyReport, InstallSummary, JobProgress, SetupPlan, Settings } from '@/lib/contract/types';
  import { app } from '@/lib/stores/app.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { updates } from '@/lib/stores/update.svelte';
  import { applyAppearance, isLinux } from '@/lib/theme';
  import { applyUpdateSwitch } from '@/lib/update';
  import { toast } from '@/lib/stores/toast.svelte';
  import { cn } from '@/lib/utils';

  let { onclose }: { onclose: () => void } = $props();

  const params = new URLSearchParams(window.location.search);
  const jump = STEP_META.find((s) => s.id === params.get('wizard'))?.id ?? null;
  const only: OnlyId | null = jump ? (params.get('only') as OnlyId | null) : app.wizardOnly;
  /** Opened again after a first setup: other words, and what is there now shows. */
  const again = !(app.overview?.first_run ?? true) || (!jump && setupDone());
  const setup = new SetupState(!again);
  const facts = $derived(setup.facts);

  const resumed = jump ? null : loadDraft(only);
  let draft = $state<Draft>(resumed ?? { ...emptyDraft(), only });
  let installs = $state<InstallSummary[]>([]);
  let scanning = $state(true);
  let scanError = $state<ContractError | null>(null);
  let showBlock = $state(false);
  let guard = $state(false);
  let heading = $state<HTMLElement | null>(null);

  let phase = $state<'idle' | 'running' | 'done' | 'failed'>('idle');
  let jobs = $state<Record<string, JobProgress>>({});
  let reports = $state<ApplyReport[]>([]);
  let runError = $state<ContractError | null>(null);
  let applyChannels = $state<string[]>([]);
  let lines = $state<ResultLine[]>([]);
  /** This run writes game text. */
  let withText = $state(false);
  /** The steps while Set up runs and after: what it turns on would change them. */
  let frozen = $state.raw<StepId[] | null>(null);

  const steps = $derived.by<StepId[]>(() => {
    if (frozen) return frozen;
    const list = stepsFor(draft, facts);
    return jump && !list.includes(jump) && draft.at === jump ? STEP_META.map((s) => s.id).filter((s) => list.includes(s) || s === jump) : list;
  });
  /** The open step; one that this setup no longer has falls back to the last seen before it. */
  const step = $derived.by(() => {
    const order = STEP_META.map((s) => s.id);
    const at = order.indexOf(draft.at);
    return Math.max(0, steps.filter((s) => order.indexOf(s) <= at).length - 1);
  });
  const cur = $derived(stepMeta(steps[step]!));

  const install = $derived(installs.find((i) => i.id === draft.install) ?? null);
  /** Review's answered dry run (ReviewStrings binds it); null while it reads or failed. */
  let reviewPlan = $state<SetupPlan | null>(null);
  const plannedChanges = $derived(changes(draft, facts));
  const strings = $derived(active(draft, facts, 'strings'));
  const block = $derived.by(() => {
    if (cur.id !== 'review') return blocker(cur.id, draft, install, facts);
    for (const s of steps.slice(0, step)) {
      const why = blocker(s, draft, install, facts);
      if (why) return `${stepMeta(s).title}: ${why}`;
    }
    return strings ? (blocker('channels', draft, install, facts) ?? reviewBlock(draft, install, reviewPlan)) : null;
  });
  const nothing = $derived(cur.id === 'review' && !block && !plannedChanges.length);
  const firstTarget = $derived.by(() => {
    if (!install) return null;
    const c = install.channels.find((x) => draft.channels[x.channel]?.consent) ?? install.channels[0];
    return c ? { install: install.id, channel: c.channel } : null;
  });
  /** Setup opened for one part starts with that part ticked, which is no choice yet: what it
   *  started with (null: it goes on where it was left, or asks about everything). */
  let untouched = $state<string | null>(null);
  const choicesOf = (d: Draft): string => JSON.stringify({ ...d, prefs: null, at: null, visited: null, replace_ack: null });
  /** Choices worth guarding: anything ticked or any step beyond the first, before Set up ran. */
  const dirty = $derived(phase === 'idle' && (untouched !== null ? choicesOf(draft) !== untouched : draft.visited.length > 1 || Object.keys(draft.want).length > 0 || Object.keys(draft.extras).length > 0));

  $effect(() => {
    if (phase !== 'done') saveDraft($state.snapshot(draft) as Draft);
  });
  $effect(() => {
    ensureChoices(draft, install);
  });
  // Preferences start from the saved Settings (so a second setup keeps them); the defaults only
  // when Settings could not be read by the time the step is shown.
  $effect(() => {
    if (draft.prefs) return;
    if (app.settings) draft.prefs = prefsFrom(app.settings);
    else if (cur.id === 'prefs' || cur.id === 'review') draft.prefs = defaultPrefs(isLinux());
  });

  /** Save the Preferences step before setup: setup may set the default channel in the same
   *  config, so this reads the saved Settings fresh and saves first. The answer is why it could
   *  not; setup goes on, and the choices can be made again in Settings. */
  async function savePrefs(): Promise<string | null> {
    const p = draft.prefs;
    if (!p) return null;
    let current: Settings;
    try {
      current = await api.getSettings();
    } catch (e) {
      return toContractError(e).message;
    }
    const next = withPrefs(current, p);
    const turnedOn = next.network.check_updates && !current.network.check_updates;
    await applyUpdateSwitch(next.network.check_updates, {
      save: () => app.saveSettings(next),
      check: () => (turnedOn ? updates.enabled() : updates.refresh()),
      refresh: () => updates.refresh(),
    });
    return null;
  }

  async function scan(deep = false) {
    scanning = true;
    scanError = null;
    try {
      const found = await api.discoverInstalls(deep);
      // Keep a folder the user browsed to.
      // The id of an install changes once it is registered (found-… -> its config id): follow
      // the chosen install by its folder, not by index.
      const prevRoot = installs.find((i) => i.id === draft.install)?.root ?? null;
      installs = [...found, ...installs.filter((i) => i.found_by === 'manual' && !found.some((f) => f.root === i.root))];
      if (!draft.install || !installs.some((i) => i.id === draft.install)) {
        const known = installs.find((i) => prevRoot !== null && i.root === prevRoot) ?? installs.find((i) => i.id === app.overview?.active_install);
        draft.install = known?.id ?? installs[0]?.id ?? null;
      }
    } catch (e) {
      scanError = toContractError(e);
    } finally {
      scanning = false;
    }
  }

  /** The game again, and with it the channels Live telemetry can be for. */
  async function lookAgain() {
    await scan();
    await telemetry.load(true);
  }

  async function browse() {
    try {
      const picked = await api.pickInstallFolder();
      if (!picked) return;
      installs = [...installs.filter((i) => i.root !== picked.root), picked];
      draft.install = picked.id;
      void telemetry.load(true);
    } catch (e) {
      toast('error', 'That folder is not a Star Citizen install', toContractError(e).message);
    }
  }

  async function focusStep() {
    await tick();
    heading?.focus();
  }

  function go(id: StepId) {
    draft.at = id;
    if (!draft.visited.includes(id)) draft.visited = [...draft.visited, id];
    showBlock = false;
    void focusStep();
  }

  /** Review waits for "Back up and replace" (the tick in its warning panel). */
  const ackMissing = $derived(cur.id === 'review' && strings && !!install && !!reviewPlan && block === ackBlock(draft, foreignPicked(draft, install, reviewPlan)));
  function showAck() {
    const tick = document.getElementById('replace-ack');
    tick?.closest('section')?.scrollIntoView({ block: 'center' });
    tick?.focus({ preventScroll: true });
  }

  function next() {
    if (block) {
      showBlock = true;
      return;
    }
    go(steps[step + 1]!);
  }

  /** A rail step is reachable when it was seen before and nothing before it blocks. */
  function reachable(i: number): boolean {
    const id = steps[i]!;
    if (phase !== 'idle' || id === 'apply' || !draft.visited.includes(id)) return false;
    return steps.slice(0, i).every((s) => !blocker(s, draft, install, facts));
  }

  /** "Change" beside a part that is on: its steps join this setup, and it opens there. */
  function change(id: FeatureId) {
    draft.revisit[id] = true;
    go(FIRST_STEP[id]);
  }

  function recommended() {
    recommend(draft, facts);
    ensureChoices(draft, install);
    draft.visited = [...new Set<StepId>([...draft.visited, 'install', 'channels', 'enhancements', 'startup'])];
    go(install ? 'review' : 'install');
  }

  async function run() {
    const list = changes(draft, facts);
    withText = list.some((c) => c.id === 'strings');
    if (withText && !install) return;
    const asked = FEATURES.filter((id) => active(draft, facts, id));
    const req = withText && install ? request(draft, install) : null;
    applyChannels = req?.channels.filter((c) => c.consent).map((c) => c.channel) ?? [];
    frozen = [...steps];
    go('apply');
    phase = 'running';
    runError = null;
    jobs = {};
    reports = [];
    lines = [];
    const made = await applyChanges(draft, setup, savePrefs, (l) => (lines = [...lines, l]));
    let set_up: string[] = [];
    if (req) {
      const off = await api.onJob((p) => {
        if (p.channel) jobs = { ...jobs, [p.channel]: p };
      });
      try {
        const res = await api.setup(req);
        set_up = applyChannels = res.set_up;
        for (const ch of res.set_up) {
          const r = await api.apply({ target: { install: res.install, channel: ch }, dry_run: false });
          reports = [...reports, r];
        }
      } catch (e) {
        runError = toContractError(e);
      } finally {
        off();
      }
    }
    const ok = !runError && !made.some((l) => l.state === 'failed');
    if (ok) {
      phase = 'done';
      clearDraft(draft.only);
      markSetupDone();
    } else {
      // Trying again goes over the same parts; what is there by then is no change any more.
      for (const id of asked) if (id !== 'strings' || runError) draft.revisit[id] = true;
      if (!runError) delete draft.revisit.strings;
      phase = 'failed';
    }
    await app.refresh();
    if (set_up[0] && !runError) app.selectChannel(set_up[0]);
  }

  function backToReview() {
    phase = 'idle';
    frozen = null;
    go('review');
  }

  /** From the Result page: close setup and show that channel's Backups (restore the other tool's file). */
  function openBackups(channel: string, restore = false) {
    app.wizardFrom = null;
    finish();
    app.selectChannel(channel);
    if (restore) app.restoreForeignFor = channel;
    app.go('backups');
  }

  /** From the Result page: close setup and open the page where a line is finished or put right. */
  function openPlace(p: Place) {
    app.wizardFrom = null;
    finish();
    if (p === 'live') app.go('telemetry');
    else if (p === 'telemetry-settings') {
      app.settingsSection = 'telemetry';
      app.go('settings');
    } else if (p === 'displays') app.go('tele-display');
    else if (p === 'window') {
      app.settingsSection = 'window';
      app.go('settings');
    } else if (p.startsWith('plugin:')) {
      app.go('settings');
      settingsNav.openPlugin(p.slice(7));
    } else app.go(p as 'game-overlay' | 'share-overlay' | 'share-lan');
  }

  function requestClose() {
    if (phase === 'running') return;
    if (dirty) guard = true;
    else {
      // Nothing was chosen: nothing to go on with next time.
      if (only && phase === 'idle') dropDraft();
      finish();
    }
  }
  function finish() {
    guard = false;
    if (!only && !again && !setupDone()) markSetupLater();
    onclose();
  }
  /** Review had nothing to do: the choices are what is there already. */
  function closeUnchanged() {
    dropDraft();
    finish();
  }
  function dropDraft() {
    phase = 'done';
    clearDraft(draft.only);
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && !guard && !document.querySelector('[data-slot=dialog-content], [data-slot=select-content]')) {
      e.preventDefault();
      requestClose();
    }
  }

  /** `?wizard=<step>`: the parts that step belongs to are ticked, and every step before it seen. */
  function openAt(id: StepId) {
    const of: Partial<Record<StepId, FeatureId[]>> = { features: [], telemetry: ['telemetry'], cockpit: ['telemetry'], screens: ['screens'], overlays: ['gameOverlay', 'streamOverlay', 'phone'], startup: [] };
    const asked = params.get('want')?.split(',').filter((x): x is FeatureId => (FEATURES as readonly string[]).includes(x));
    for (const f of asked ?? of[id] ?? ['strings']) {
      setWant(draft, facts, f, true);
      if (facts.on[f]) draft.revisit[f] = true;
    }
    if (only) setOnly(draft, facts, only);
    ensureChoices(draft, install);
    const before = stepsFor(draft, facts);
    draft.visited = before.slice(0, Math.max(1, before.indexOf(id)));
    go(id);
    if (id === 'apply') void run();
  }

  onMount(() => {
    // The keyboard starts in the wizard, not in the page behind it.
    void focusStep();
    const load = setup.load();
    void (async () => {
      await scan();
      // Resuming and opening at a step both need to know what is there.
      await load;
      if (jump) return openAt(jump);
      if (resumed) {
        const list = stepsFor(draft, facts);
        const end = Math.min(Math.max(0, list.indexOf(draft.at)), list.length - 2);
        // The step it was left at, or the first before it that no longer holds.
        const at = list.slice(0, end).find((s) => blocker(s, draft, install, facts)) ?? list[end]!;
        if (at !== draft.at) go(at);
      } else if (only) {
        setOnly(draft, facts, only);
        go(stepsFor(draft, facts)[0]!);
        // The channels' own defaults are in by then.
        await tick();
        untouched = choicesOf(draft);
      }
    })();
    const beforeUnload = (e: BeforeUnloadEvent) => {
      if (dirty || phase === 'running') e.preventDefault();
    };
    window.addEventListener('beforeunload', beforeUnload);
    return () => {
      window.removeEventListener('beforeunload', beforeUnload);
      // The Preferences step previews the theme; leaving without saving puts the saved look back.
      if (app.settings) applyAppearance(app.settings.appearance);
    };
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="bg-background tactical-grid fixed inset-0 z-40 flex items-stretch justify-center overflow-y-auto p-2 sm:p-6" role="presentation">
  <div
    class="glass chamfer-md chamfer-edge shadow-glow-md border-primary/30 relative [--chamfer-edge:color-mix(in_oklab,var(--primary)_30%,transparent)] my-auto flex h-full max-h-[min(1200px,100%)] w-full max-w-[min(1440px,100%)] flex-col border"
    role="dialog"
    aria-modal="true"
    aria-labelledby="wizard-title"
  >
    <header class="flex items-start justify-between gap-4 border-b px-4 pt-3 pb-3 sm:px-6 sm:pt-5 sm:pb-4">
      <div>
        {#if !only}<div class="eyebrow text-primary">{again ? 'Setup' : 'First-run setup'}</div>{/if}
        <h1 id="wizard-title" class="text-h1">{only ? 'Setup: ' + (only === 'startup' ? 'Starting up' : FEATURE_TEXT[only].name) : again ? 'Change your setup' : 'Set up StarOrg Codex'}</h1>
      </div>
      <!-- Once done, the footer's "Open StarOrg Codex" is the one way out. -->
      {#if phase !== 'done'}
        <Button variant="ghost" size="sm" onclick={requestClose} disabled={phase === 'running'}><X aria-hidden="true" /> {phase === 'failed' || (again && !dirty) ? 'Close' : 'Set up later'}</Button>
      {/if}
    </header>

    <nav aria-label="Setup steps" class="border-b px-6 py-3 max-sm:hidden">
      <ol class="flex items-center gap-1">
        {#each steps as id, i (id)}
          {@const s = stepMeta(id)}
          {@const isNow = i === step}
          {@const isDone = i < step || phase === 'done'}
          {@const can = reachable(i) && !isNow}
          <li class="flex min-w-0 flex-auto items-center gap-1 last:flex-none">
            <button
              type="button"
              class={cn(
                'focus-visible:ring-ring/70 flex min-w-0 shrink items-center gap-2 rounded-md px-1 py-1 text-left outline-none focus-visible:ring-2',
                can ? 'hover:bg-accent/60 cursor-pointer' : 'cursor-default',
              )}
              aria-current={isNow ? 'step' : undefined}
              aria-disabled={!can}
              title={s.title}
              onclick={() => can && go(id)}
            >
              <span
                class={cn(
                  'chamfer-xs mono flex size-7 shrink-0 items-center justify-center text-[12px] font-semibold',
                  isNow ? 'bg-primary text-primary-foreground shadow-glow-sm' : isDone ? 'bg-success/20 text-success' : 'bg-muted text-muted-foreground',
                )}
                aria-hidden="true"
              >
                {#if isDone && !isNow}<Check class="size-3.5" />{:else}{i + 1}{/if}
              </span>
              <!-- With many steps on a narrow window only the open one is named. -->
              <span class={cn('min-w-0 truncate text-[12.5px] whitespace-nowrap', isNow ? 'font-semibold' : 'text-muted-foreground', !isNow && (steps.length > 10 ? 'hidden 2xl:inline' : steps.length > 7 ? 'hidden xl:inline' : 'hidden lg:inline'))} aria-hidden="true">{s.short}</span>
              <span class="sr-only">Step {i + 1} of {steps.length}: {s.title}{isDone && !isNow ? ', done' : ''}</span>
            </button>
            {#if i < steps.length - 1}<span class={cn('h-px min-w-2 flex-1', i < step ? 'bg-success/50' : 'bg-border')} aria-hidden="true"></span>{/if}
          </li>
        {/each}
      </ol>
    </nav>

    <div class="min-h-0 flex-1 overflow-y-auto px-4 py-4 sm:px-6 sm:py-5">
      <div class="mx-auto grid max-w-6xl grid-cols-[minmax(0,1fr)] gap-4">
        <div>
          <div class="eyebrow text-muted-foreground">Step {step + 1} of {steps.length}</div>
          <h2 id="wizard-step-title" bind:this={heading} tabindex="-1" class="text-[18px] font-semibold outline-none">{cur.title}</h2>
        </div>
        {#if !setup.ready && cur.id !== 'install' && !(cur.id === 'features' && !again)}
          <p class="text-muted-foreground" role="status">Reading what is set up now…</p>
        {:else if cur.id === 'features'}
          <StepFeatures {draft} {facts} onchange={change} onrecommended={recommended} />
        {:else if cur.id === 'install'}
          <StepInstall {installs} {scanning} error={scanError} bind:value={draft.install} onscan={scan} onbrowse={browse} />
        {:else if cur.id === 'channels' && install}
          <StepChannels {install} {draft} />
        {:else if cur.id === 'enhancements'}
          <StepEnhancements {draft} target={firstTarget} {install} />
        {:else if cur.id === 'telemetry'}
          <StepTelemetry {draft} {facts} onlook={lookAgain} looking={scanning} />
        {:else if cur.id === 'cockpit'}
          <StepCockpit {draft} {facts} />
        {:else if cur.id === 'screens'}
          <StepScreens {draft} {facts} canPlace={setup.mons?.can_place ?? true} error={setup.monsError} reading={!setup.mons} onread={() => void setup.readScreens()} onphone={() => { setWant(draft, facts, 'phone', true); setWant(draft, facts, 'screens', false); go('overlays'); }} />
        {:else if cur.id === 'overlays'}
          <StepOverlays {draft} {facts} {setup} />
        {:else if cur.id === 'prefs' && draft.prefs}
          <StepPrefs prefs={draft.prefs} />
        {:else if cur.id === 'startup'}
          <StepStartup {draft} {facts} />
        {:else if cur.id === 'review'}
          <StepReview {draft} {facts} {steps} {install} bind:plan={reviewPlan} onedit={go} />
        {:else if cur.id === 'apply'}
          <StepApply channels={applyChannels} {phase} {jobs} {reports} {lines} strings={withText} error={runError} onretry={run} onbackups={openBackups} onplace={openPlace} />
        {/if}
      </div>
    </div>

    <footer class="flex flex-wrap items-center gap-3 border-t px-4 py-3 sm:px-6">
      {#if (showBlock || cur.id === 'review') && block}
        <p id="wizard-block" class="text-warning flex items-center gap-1.5" role="alert"><TriangleAlert class="size-4" aria-hidden="true" /> {block}</p>
        <!-- The tick it asks for can be below the edge of a small window. -->
        {#if ackMissing}<Button variant="link" size="sm" class="px-0" onclick={showAck}>Show it</Button>{/if}
      {/if}
      {#if phase === 'running'}
        <p class="text-muted-foreground" role="status">{withText ? `Applying to ${applyChannels.join(' and ')}. Keep this window open; it takes a minute or two.` : 'Setting up. Keep this window open.'}</p>
      {/if}
      <span class="flex-1"></span>
      {#if cur.id !== 'apply'}
        <Button variant="outline" onclick={() => go(steps[step - 1]!)} disabled={step === 0}><ArrowLeft aria-hidden="true" /> Back</Button>
      {/if}
      {#if nothing}
        <p class="text-muted-foreground" role="status">Nothing to change.</p>
        <Button onclick={closeUnchanged}>Close</Button>
      {:else if cur.id === 'review'}
        <ApplyButton label={strings ? 'Set up and apply' : 'Set up'} onclick={run} disabled={!!block || !setup.ready} describedby={block ? 'wizard-block' : undefined} />
      {:else if cur.id === 'apply'}
        {#if phase === 'failed'}
          <Button variant="outline" onclick={backToReview}><ArrowLeft aria-hidden="true" /> Back to review</Button>
        {:else if phase === 'done'}
          <Button onclick={finish}>{again ? 'Close' : 'Open StarOrg Codex'} <ArrowRight aria-hidden="true" /></Button>
        {/if}
      {:else}
        <!-- Dimmed (outline) while the step is not done yet; a press still says why. -->
        <Button variant={block ? 'outline' : 'default'} onclick={next} aria-describedby={showBlock && block ? 'wizard-block' : undefined}>Next <ArrowRight aria-hidden="true" /></Button>
      {/if}
    </footer>
  </div>
</div>

<Dialog.Root bind:open={guard}>
  <Dialog.Content>
    <Dialog.Header>
      <Dialog.Title>Leave setup for now?</Dialog.Title>
      <Dialog.Description>
        {again ? 'Nothing in this visit has been changed yet. What was set up before stays as it is. Your choices are kept for next time.' : 'Nothing has been changed yet. Your choices are kept, and setup continues where you left off.'}
      </Dialog.Description>
    </Dialog.Header>
    <Dialog.Footer>
      <Button variant="outline" onclick={() => (guard = false)}>Keep setting up</Button>
      <Button onclick={finish}>Leave setup</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
