<script lang="ts">
  /** Starting up: with the PC, minimized or not, and what opens with the game. Everything shows what is there now until it is changed. */
  import RadioCard from './RadioCard.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import SwitchRow, { SWITCH_INDENT } from '@/components/common/SwitchRow.svelte';
  import { AUTOSTART_LABEL, autostartLine } from '@/lib/autostart';
  import { AUTO_TRIGGERS, AUTO_TRIGGER_LABELS, autoWhat, backgroundNote, type AutoTrigger } from '@/lib/displayAutoOpen';
  import { relaySendsTo } from '@/lib/relay';
  import { lan } from '@/lib/stores/lan.svelte';
  import { relay } from '@/lib/stores/relay.svelte';
  import type { Draft } from './draft.svelte';
  import { active, overlayChoice, screensChoice, startupChoice, wants, type Facts, type StartupChoice } from './features';

  let { draft, facts }: { draft: Draft; facts: Facts } = $props();

  const c = $derived(startupChoice(draft, facts));
  const tray = $derived(!!facts.window?.tray_available);
  const tele = $derived(wants(draft, facts, 'telemetry'));
  const screens = $derived(tele && wants(draft, facts, 'screens'));
  const over = $derived(tele && wants(draft, facts, 'gameOverlay'));
  const sc = $derived(active(draft, facts, 'screens') ? screensChoice(draft, facts) : null);
  const gone = $derived(c.what !== 'new' && autoWhat(c.what, facts.sets).kind === 'gone');
  const which = $derived<{ id: StartupChoice['what']; label: string }[]>([
    { id: 'last', label: 'What I opened last' },
    ...(sc?.target === 'new' ? [{ id: 'new' as const, label: `${sc.name.trim() || 'My screens'} (from this setup)` }] : []),
    ...facts.sets.map((s) => ({ id: `set:${s.id}` as const, label: s.name })),
    ...(gone ? [{ id: c.what, label: 'A set that is gone' }] : []),
  ]);
  const auto = $derived(autostartLine(facts.autostart));
</script>

<div class="grid max-w-3xl gap-5">
  <section class="grid gap-1" aria-labelledby="start-pc">
    <h3 id="start-pc" class="eyebrow text-muted-foreground">With the PC</h3>
    <SwitchRow id="start-autostart" label={AUTOSTART_LABEL} hint={auto.text} checked={c.autostart} disabled={!facts.autostart?.available} onchange={(v) => (draft.startup.autostart = v)} />
    <SwitchRow id="start-minimized" label="Start minimized" hint="The app starts without showing its window." checked={c.minimized} disabled={!facts.window} onchange={(v) => (draft.startup.minimized = v)} />
    {#if c.minimized}
      <div class={SWITCH_INDENT}>
        {#if tray}
          <fieldset>
            <legend class="sr-only">Where it starts</legend>
            <div class="grid gap-2 sm:grid-cols-2">
              <RadioCard name="start-where" value="tray" group={c.where} onselect={() => (draft.startup.where = 'tray')}><span class="pr-6 font-medium">In the tray</span><span class="text-muted-foreground text-[12.5px]">Only its small icon by the clock. Click it to show the window.</span></RadioCard>
              <RadioCard name="start-where" value="taskbar" group={c.where} onselect={() => (draft.startup.where = 'taskbar')}><span class="pr-6 font-medium">On the taskbar</span><span class="text-muted-foreground text-[12.5px]">Its button is there, the window is not open.</span></RadioCard>
            </div>
          </fieldset>
        {:else}<p class="text-muted-foreground text-[12.5px]">No system tray found on this desktop: it starts minimized on the taskbar.</p>{/if}
      </div>
    {/if}
  </section>

  {#if screens || over}
    <fieldset class="grid min-w-0 gap-2">
      <legend class="eyebrow text-muted-foreground mb-1">With the game</legend>
      {#if screens}
        <SwitchRow id="start-open" label="Open my displays when the game starts" hint="Once for each start of the game. Close them and they stay closed until the next one." checked={c.openOn} onchange={(v) => (draft.startup.openOn = v)} />
        {#if c.openOn}
          <div class="grid gap-3 {SWITCH_INDENT}">
            <div class="grid gap-1.5 sm:grid-cols-[4rem_minmax(0,1fr)] sm:items-center">
              <label for="start-what">Which</label>
              <SelectField id="start-what" ariaLabel="Which displays open with the game" options={which} value={c.what} onchange={(v) => (draft.startup.what = v)} class="w-full max-w-80" />
              <label for="start-when">When</label>
              <SelectField id="start-when" ariaLabel="When they open" options={AUTO_TRIGGERS.map((t) => ({ id: t, label: AUTO_TRIGGER_LABELS[t] }))} value={c.trigger} onchange={(v: AutoTrigger) => (draft.startup.trigger = v)} class="w-full max-w-80" />
            </div>
            {#if gone}<p class="text-warning text-[12.5px]">The set it opened is gone: it opens what you opened last.</p>{/if}
            {#if c.trigger !== 'start'}<p class="text-muted-foreground text-[12.5px]">{backgroundNote(relaySendsTo(relay.status), lan.sharing)}</p>{/if}
          </div>
          <SwitchRow id="start-close" label="Close them when the game closes" checked={c.close} onchange={(v) => (draft.startup.close = v)} />
        {/if}
      {/if}
      {#if over}<p class="text-muted-foreground text-[12.5px]">The overlay over the game comes and goes with the game by itself, on {facts.gameOverlay?.screenWords(overlayChoice(draft, facts).monitor) ?? 'the main screen'}.</p>{/if}
    </fieldset>
  {:else if (facts.has.screens || facts.has.gameOverlay) && !tele}
    <p class="text-muted-foreground text-[12.5px]">Displays and the overlay can only open with the game while Live telemetry is on.</p>
  {/if}
</div>
