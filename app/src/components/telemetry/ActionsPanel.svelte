<script lang="ts">
  /**
   * Live telemetry -> Actions: the inputs the game lists as triggerable, by category, each a
   * stateful button (ActionButton.svelte) and, for holdable ones, a Hold button. Pressing needs
   * "Allow game actions" (Settings > Add-ons > Live telemetry, "Metrics + actions"); the list shows either
   * way. The dangerous actions (self destruct, eject, power off...) ask every time.
   *
   * The list, the states and the presses are the main window's controls store
   * (lib/stores/controls.svelte.ts, shared with the quick bar): the state an action changes
   * ("Gear · DOWN"), resolved in Rust from the latest frame and sc-telemetry's action-state map
   * (`telemetry_control_states`, asked about once a second while a button is on screen, never
   * with each frame). The text is always there; the colour marks a state the pilot does not want
   * (caution), not on/off. A group whose field was never seen changing in game shows no state; an
   * unknown state reads N/A, neutral. A mode game data says the ship lacks reads e.g. NO MINING
   * and stays pressable. A press goes pending at once and shows its answer for 1.5 s; FAILED on a
   * group with a known issue reads UNSUPPORTED and that group stays N/A for this ship class until
   * Refresh.
   */
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Search from '@lucide/svelte/icons/search';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ActionButton from '@/components/telemetry/controls/ActionButton.svelte';
  import { groupActions, humanName } from '@/lib/telemetry';
  import { gameActionsOn } from '@/lib/actionsPad';
  import { cellsOf } from '@/lib/cockpit/controlSets';
  import { controls } from '@/lib/stores/controls.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let query = $state('');
  let holdMs = $state(1000);

  // "Allow game actions": the same switch the display window's Actions page reads first
  // (lib/actionsPad.ts `gameActionsOn`, through `mainReady`); that page also waits for a stream
  // connected to the game (`localReady`), this tab does not. Both press through the same
  // telemetry_trigger gate.
  const triggersOn = $derived(gameActionsOn(telemetry.status?.settings));
  /** Raw action names only in Developer mode. */
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  const list = $derived(controls.list);
  const states = $derived(controls.states);

  // This page's status line speaks each answer (the quick bar's goes quiet meanwhile).
  $effect(() => controls.ownStatus());
  // Poll the control states while the card draws buttons and is on screen (a scrolled-away card
  // does not ask).
  let cardEl = $state<HTMLElement | null>(null);
  let onScreen = $state(true);
  $effect(() => {
    const el = cardEl;
    if (!el || typeof IntersectionObserver === 'undefined') return;
    const io = new IntersectionObserver((entries) => (onScreen = entries.some((e) => e.isIntersecting)));
    io.observe(el);
    return () => io.disconnect();
  });

  const groups = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const acts = (list?.actions ?? []).filter((a) => !q || a.action_name.includes(q) || a.category.includes(q) || humanName(a.action_name).toLowerCase().includes(q));
    return groupActions(acts.map((a) => ({ ...a, holdable: false }))).map((g) => ({ category: g.category, cells: cellsOf(g.actions.map((a) => a.action_name)) }));
  });
  const count = $derived(list?.actions.length ?? 0);
  $effect(() => {
    if (count > 0 && onScreen) return controls.hold();
  });
  const hold = $derived(Math.max(1, Math.min(10000, Math.round(holdMs) || 1000)));
</script>

<Card.Root aria-labelledby="tele-actions" bind:ref={cardEl}>
  <Card.Header>
    <Card.Title id="tele-actions" class="flex flex-wrap items-center gap-2">
      Actions
      <ToneBadge tone={triggersOn ? 'warning' : 'muted'} label={triggersOn ? 'Game actions allowed' : 'Read only'} />
      <span class="text-muted-foreground text-[12px] font-normal">{count} listed by the game{list?.source === 'mock' ? ' (synthetic)' : ''}</span>
    </Card.Title>
    <Card.Description class="text-[12px]">
      {#if triggersOn}
        A press acts in your game at once. Dangerous ones ask first, every time.
      {:else}
        Pressing is off ("Allow game actions"). Choose "Metrics + actions" under <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={() => ((app.settingsSection = 'telemetry'), app.go('settings'))}>Settings > Add-ons > Live telemetry</button> to use these buttons.
      {/if}
    </Card.Description>
  </Card.Header>
  <Card.Content class="@container/actions grid gap-3">
    <div class="flex flex-wrap items-center gap-2">
      <div class="relative min-w-48 flex-1">
        <Search class="text-muted-foreground absolute top-1/2 left-2 size-3.5 -translate-y-1/2" aria-hidden="true" />
        <Input class="h-8 pl-7 text-[13px]" placeholder="Filter actions" aria-label="Filter actions" bind:value={query} />
      </div>
      <label class="text-muted-foreground flex items-center gap-1.5 text-[12px]">Hold for
        <Input type="number" min={100} max={10000} step={100} class="h-8 w-20 font-mono text-[12px]" bind:value={holdMs} /> ms
      </label>
      <Button variant="ghost" size="sm" disabled={controls.loading} onclick={() => void controls.load()}><RefreshCw class={cn(controls.loading && 'animate-spin')} aria-hidden="true" /> Refresh</Button>
    </div>
    {#if controls.loadError}<p class="text-warning text-[12px]">The game did not answer: {controls.loadError}</p>{:else if list?.error}<p class="text-warning text-[12px]">The game did not answer: {list.error}</p>{/if}
    {#if states && count > 0}
      <p id="tele-actions-legend" class="text-muted-foreground text-[12px]">
        States come from the game's live data. Amber marks a state you usually do not want; a state the game does not report is not shown (the button's tooltip says so).{states.stale ? ' No recent frame: states read NO DATA.' : ''}{states.caps_known ? '' : ' No game data for this ship yet, so modes it lacks are not labelled.'}
      </p>
    {/if}
    {#if count === 0}
      <p class="text-muted-foreground text-[12px]">{list?.source === 'none' ? 'Start reading the game to see its actions.' : 'The game lists its actions once you have spawned (and only with its trigger setting on).'}</p>
    {:else}
      <div class="grid gap-3">
        {#each groups as g (g.category)}
          <section aria-label={humanName(g.category)}>
            <h3 class="eyebrow text-muted-foreground mb-1">{humanName(g.category)}</h3>
            <ul class="grid items-start gap-1.5 @min-[420px]/actions:grid-cols-2 @min-[700px]/actions:grid-cols-3">
              {#each g.cells as c (c.kind === 'one' ? c.action : `row:${c.group}`)}
                <li class={cn('grid gap-1 rounded-md border px-2 py-1.5', c.kind === 'row' && '@min-[420px]/actions:col-span-2')}>
                  {#if c.kind === 'one'}
                    <div class="text-[13px] [overflow-wrap:anywhere]" title={internal ? c.action : undefined}>{humanName(c.action)}</div>
                    {#if internal}<div class="mono text-muted-foreground text-[11px] [overflow-wrap:anywhere]">{c.action}</div>{/if}
                    {@const note = controls.view(c.action).note}
                    {#if note}<p class="text-muted-foreground line-clamp-2 text-[11px] [overflow-wrap:anywhere]" title={note}>{note}</p>{/if}
                  {:else if internal}
                    <div class="mono text-muted-foreground text-[11px] [overflow-wrap:anywhere]">{c.actions.join(', ')}</div>
                  {/if}
                  <ActionButton cell={c} size="tab" {hold} />
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      </div>
    {/if}
    <p class="text-[12px]" aria-live="polite">
      {#if controls.status}<span class={controls.status.ok ? 'text-success' : 'text-warning'}>{controls.status.text}</span>{/if}
    </p>
  </Card.Content>
</Card.Root>
