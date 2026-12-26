<script lang="ts">
  /**
   * Live telemetry -> Missions (Settings > Advanced > Experimental > "Missions", under "Read Game.log
   * events"; docs/telemetry-missions.md): the contracts the channel's Game.log names, read from
   * the host's missions fold. Four parts, each with its own heading, in two columns where the
   * screen is wide (contracts, cooldowns and runs left; the farm right), under a one-line server
   * health badge that opens the Session tab (package C moved the earnings and the server block
   * there: SessionPanel, ServerPanel):
   * - Open contracts (the one the game tracks marked; details, respawn time, systems, item
   *   rewards and blueprint rewards when game data is loaded; the place its words name, or its one system, with
   *   a button that opens StarOrg Lab's map there. A paired device gets no places);
   * - Cooldowns of the contracts you finished: the latest time is firm, the earliest an
   *   estimate (decision 15), never shown as "available";
   * - The recent runs with their payouts (from the live stream's wallet changes, memory only);
   * - Farming now (package B, FarmPanel, first on the right): the contracts you farm, each
   *   cooldown's stage and window bar. While quiet (joined, no contract touched on this visit)
   *   the farm and the cooldowns hide behind one line with a "Show them" button that holds for
   *   the visit (the session's start).
   *
   * Polled every 2 s while on screen and the window is shown (`telemetry_missions`); the
   * cooldowns when the view or the history moved, or every 15 s. Nothing per frame.
   */
  import ClipboardList from '@lucide/svelte/icons/clipboard-list';
  import Crosshair from '@lucide/svelte/icons/crosshair';
  import MapPin from '@lucide/svelte/icons/map-pin';
  import * as Card from '@/components/ui/card';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { Button } from '@/components/ui/button';
  import CooldownBar from './CooldownBar.svelte';
  import { cn } from '@/lib/utils';
  import FarmPanel from './FarmPanel.svelte';
  import type { MissionCooldowns, MissionsView } from '@/lib/contract/telemetry';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import { getTransport } from '@/lib/contract/client';
  import { clock, durationText } from '@/lib/telemetry';
  import { mapLinks } from '@/lib/designer/contractMap';
  import { labHas } from '@/lib/lab';
  import { openLab } from '@/lib/links';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { HEALTH_VIEW, PAYOUT_RULE, QUIET_TEXT, RESULT_VIEW, STAGE_VIEW, auec, cooldownLine, objectivesText, quietHidden, relText, signed, windowBar } from '@/lib/missions';

  /** The run history's revision as the view last said (null: no view), for the stats panel. */
  let {
    historyRev = $bindable(null),
    openCount = $bindable(null),
    onsession,
    wide = false,
  }: {
    historyRev?: number | null;
    openCount?: number | null;
    onsession?: () => void;
    /** Three columns from 1400 px (the telemetry display on the Edge): open contracts; cooldowns over Farming now; recent runs. */
    wide?: boolean;
  } = $props();
  /** `wide` only: the class at 1400 px of container and more. */
  const w3 = (c: string) => (wide ? c : '');

  /** Rows of a list drawn at most (the view holds 20 recent runs, 8 cooldowns). */
  const RECENT_SHOWN = 10;
  const POLL_MS = 2000;
  const COOLDOWNS_EVERY_MS = 15_000;

  let view = $state.raw<MissionsView | null>(null);
  let cooldowns = $state.raw<MissionCooldowns | null>(null);
  let loaded = $state(false);
  let now = $state(Date.now());
  let root = $state<HTMLDivElement | null>(null);
  let onScreen = $state(false);
  let pageShown = $state(typeof document === 'undefined' || document.visibilityState === 'visible');

  $effect(() => {
    const el = root;
    if (!el || typeof IntersectionObserver === 'undefined') {
      onScreen = !!el;
      return;
    }
    const io = new IntersectionObserver((entries) => (onScreen = entries.some((e) => e.isIntersecting)));
    io.observe(el);
    return () => io.disconnect();
  });

  $effect(() => {
    if (typeof document === 'undefined') return;
    const on = () => (pageShown = document.visibilityState === 'visible');
    document.addEventListener('visibilitychange', on);
    return () => document.removeEventListener('visibilitychange', on);
  });

  // Every 2 s while on screen and shown; nothing otherwise. Primitive dependencies only.
  $effect(() => {
    if (!(onScreen && pageShown)) return;
    let alive = true;
    let busy = false;
    let seen = '';
    let coolAt = 0;
    const poll = async () => {
      if (busy) return;
      busy = true;
      try {
        const v = await telemetryApi.missions();
        if (!alive) return;
        view = v;
        historyRev = v?.history_rev ?? null;
        loaded = true;
        now = Date.now();
        const mark = v ? `${v.version}/${v.history_rev}` : '';
        if (v && (mark !== seen || now - coolAt >= COOLDOWNS_EVERY_MS)) {
          seen = mark;
          coolAt = now;
          const c = await telemetryApi.missionCooldowns();
          if (alive) cooldowns = c;
        } else if (!v) cooldowns = null;
      } catch {
        if (alive) loaded = true;
      } finally {
        busy = false;
      }
    };
    void poll();
    const t = setInterval(poll, POLL_MS);
    return () => {
      alive = false;
      clearInterval(t);
    };
  });

  /** A paired device: it gets no places, and says where they are. */
  let remote = $state(false);
  void getTransport().then((t) => (remote = t.kind === 'remote'));
  /** The Lab has LIVE and PTU maps only: elsewhere a place shows without its button. */
  const mapChannel = $derived(labHas(telemetry.mapChannel) ? telemetry.mapChannel : null);
  const health = $derived(view?.health ?? null);
  const hv = $derived(health ? HEALTH_VIEW[health.level] : null);
  const active = $derived(Array.isArray(view?.active) ? view.active : []);
  // The tab's "N open" badge (null: no view).
  $effect(() => {
    openCount = view ? active.length : null;
  });
  const recent = $derived(Array.isArray(view?.recent) ? view.recent.slice(0, RECENT_SHOWN) : []);
  const cool = $derived(Array.isArray(cooldowns?.items) ? cooldowns.items : []);
  const wallet = $derived(view?.wallet ?? null);
  const tracked = $derived(view?.tracked_contract ?? null);
  const farm = $derived(cooldowns?.farm ?? null);
  /** This visit (the session's start; -1 before one): "Show them" holds for it only. */
  const visit = $derived(view?.session.start_ms ?? -1);
  let shownFor = $state<number | null>(null);
  const hidden = $derived(quietHidden(farm, shownFor, visit));
</script>

<div bind:this={root}>
  <Card.Root aria-labelledby="tele-missions">
    <Card.Header>
      <Card.Title id="tele-missions" class="flex flex-wrap items-center gap-2">
        <ClipboardList class="size-4" aria-hidden="true" /> Missions
      </Card.Title>
      <Card.Description class="text-[12px]">
        Contracts this channel's Game.log names, and how the server looks from it. No mission id or wallet balance is kept or shown. Titles are shown as the game wrote them and can name a player (a bounty target); they stay in memory and are never saved.
        {#if view?.backfill_pending}Reading {view.backfill_pending} older logs into the mission history…{/if}
      </Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-4 text-[12px]">
      {#if !loaded}
        <p class="text-muted-foreground">Reading missions…</p>
      {:else if !view}
        <p class="text-muted-foreground">Missions start with the Game.log reader: start Live telemetry for a channel, with "Read Game.log events" and "Missions" on.</p>
      {:else}
        {#if hv && health}
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-muted-foreground">Server</span>
            <ToneBadge tone={hv.tone} label={health.level === 'unknown' ? hv.label : `${hv.label} · ${health.score}`} hint={hv.hint} />
            {#if health.reasons[0]}<span class="text-muted-foreground min-w-0 [overflow-wrap:anywhere]">{health.reasons[0]}</span>{/if}
            {#if onsession}<Button size="xs" variant="outline" onclick={onsession}>Session and server</Button>{/if}
          </div>
        {/if}
        <div class={cn('grid gap-x-6 gap-y-4 @min-[1000px]/tele:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]', w3('@min-[1400px]/tele:grid-cols-3 @min-[1400px]/tele:grid-rows-[auto_1fr]'))}>
          <div class={cn('grid content-start gap-4', w3('@min-[1400px]/tele:contents'))}>
            <section class={cn('grid content-start gap-1.5', w3('@min-[1400px]/tele:row-span-2'))} aria-labelledby="tele-missions-active">
              <h3 id="tele-missions-active" class="text-[13px] font-medium">Open contracts <span class="text-muted-foreground font-normal">{active.length}</span></h3>
              {#if active.length === 0}
                <p class="text-muted-foreground">No open contract. One shows here when you accept it in game.</p>
              {:else}
                <ul class="grid gap-1" aria-label="Open contracts, newest first">
                  {#each active as m (m.key)}
                    {@const obj = objectivesText(m.objectives_done, m.objectives_total)}
                    <li class="grid gap-0.5 rounded-md border px-2 py-1.5">
                      <div class="flex flex-wrap items-center gap-2">
                        <span class="font-medium [overflow-wrap:anywhere]">{m.title}</span>
                        {#if m.tracked === true}<ToneBadge tone="info" label="Tracked" icon={Crosshair} hint="The contract the game tracks now (live stream)" />{:else if m.tracked === null}<ToneBadge tone="muted" label="Tracked?" hint="The game tracks a contract but says too little to tell which" />{/if}
                        {#if m.shared}<ToneBadge tone="muted" label="Shared" hint="Someone else's contract you joined: no cooldown of yours comes from it" />{/if}
                        {#if m.blueprint}<ToneBadge tone="info" label="Blueprint" hint="The title carries a [BP] tag: a blueprint reward is possible" />{/if}
                      </div>
                      <div class="text-muted-foreground flex flex-wrap gap-x-3 gap-y-0.5">
                        {#if m.mission_type}<span>{m.mission_type}</span>{/if}
                        {#if m.giver}<span>{m.giver}</span>{/if}
                        {#if m.accepted_ms !== null}<span>since {clock(m.accepted_ms)}</span>{/if}
                        {#if m.expires_ms !== null}<span class={m.expires_ms < now ? 'text-warning' : ''}>ends {relText(m.expires_ms, now)}{m.expires_basis === 'game' ? " (the game's time)" : ''}</span>{/if}
                      </div>
                      {#if m.objective || obj}<div>{m.objective ?? ''}{#if m.objective && obj}{' · '}{/if}{#if obj}<span class="text-muted-foreground">{obj}</span>{/if}</div>{/if}
                      {#each mapLinks(m.map) as l, i (i)}
                        {#if l.name || mapChannel}
                          <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
                            {#if l.name}<span class="flex items-center gap-1 [overflow-wrap:anywhere]"><MapPin class="size-3.5 shrink-0" aria-hidden="true" />{l.name}</span>{/if}
                            {#if mapChannel}
                              {@const words = l.name ? 'Open on map' : `Open ${l.system} map`}
                              <Button size="xs" variant="outline" class="pointer-coarse:min-h-11" aria-label="{words}{l.name ? `: ${l.name}` : ''} (your browser)" title="On StarOrg Lab, in your browser" onclick={() => void openLab(mapChannel, l.target)}>{words}</Button>
                            {/if}
                          </div>
                        {/if}
                      {/each}
                      {#if m.details}
                        {@const d = m.details}
                        <div class="text-muted-foreground flex flex-wrap gap-x-3 gap-y-0.5">
                          {#if d.cooldown_min}<span>Cooldown {d.cooldown_min.min === d.cooldown_min.max ? `${d.cooldown_min.max} min` : `${d.cooldown_min.min} to ${d.cooldown_min.max} min`}</span>{/if}
                          {#if d.respawn_min}<span>Back on the board after {d.respawn_min.min === d.respawn_min.max ? `${d.respawn_min.max} min` : `${d.respawn_min.min} to ${d.respawn_min.max} min`}</span>{/if}
                          {#if d.systems.length}<span>In {d.systems.join(', ')}</span>{/if}
                          {#if d.item_rewards}<span>{d.item_rewards} item {d.item_rewards === 1 ? 'reward' : 'rewards'}</span>{/if}
                          {#if d.once_only}<span>Once only</span>{/if}
                          {#if d.crime_stat}<span>Crime stat {d.crime_stat.min} to {d.crime_stat.max}</span>{/if}
                          {#if d.min_standing}<span>Needs {d.min_standing.label ?? d.min_standing.name}</span>{/if}
                          {#each d.reputation as r, i (i)}<span>{signed(r.amount)} {r.label}{r.affinity ? ' affinity' : ''}</span>{/each}
                        </div>
                      {/if}
                      {#if m.rewards}
                        {@const r = m.rewards}
                        <div class="text-muted-foreground">
                          Blueprints: {r.total} possible{#if r.owned_known}, {r.owned} owned{#if r.unsure}, {r.unsure} not sure{/if}{#if r.missing.length}; missing {r.missing.join(', ')}{/if}{:else}{' '}(owned ones not known for this channel){/if}
                        </div>
                      {/if}
                    </li>
                  {/each}
                </ul>
              {/if}
              {#if tracked?.present && tracked.matched === 'id_unverified'}<p class="text-muted-foreground">The tracked contract was matched by its id only; that this id is Game.log's mission id is not verified.</p>{/if}
              {#if remote && active.length}<p class="text-muted-foreground">Open on map works on the PC.</p>{/if}
              <p class="text-muted-foreground">Game data has no contract time limits yet, so an open contract shows an end time only when the game tracks it and says so.</p>
            </section>

            <section class={cn('grid content-start gap-1.5', w3('@min-[1400px]/tele:col-start-2 @min-[1400px]/tele:row-start-1'))} aria-labelledby="tele-missions-cool">
              <h3 id="tele-missions-cool" class="text-[13px] font-medium">Cooldowns {#if !hidden}<span class="text-muted-foreground font-normal">{cool.length}</span>{/if}</h3>
              {#if hidden}
                <div class="flex flex-wrap items-center gap-2">
                  <p class="text-muted-foreground">{QUIET_TEXT}</p>
                  <Button size="xs" variant="outline" onclick={() => (shownFor = visit)}>Show them</Button>
                </div>
              {:else if cool.length === 0}
                <p class="text-muted-foreground">No contract of yours on cooldown. A contract you finish shows here until it is back on the board.</p>
              {:else}
                <ul class="grid gap-1" aria-label="Cooldowns, soonest first">
                  {#each cool as c (c.key)}
                    {@const line = cooldownLine(c, now)}
                    {@const rv = RESULT_VIEW[c.result]}
                    {@const bar = windowBar(c.last_end_ms, c.earliest_ms, c.latest_ms, now)}
                    <li class="grid gap-0.5 rounded-md border px-2 py-1.5">
                      <div class="flex flex-wrap items-center gap-2">
                        <span class="font-medium [overflow-wrap:anywhere]">{c.title}</span>
                        <ToneBadge tone={rv.tone} label={rv.label} hint={rv.hint} />
                        {#if line.stage}{@const sv = STAGE_VIEW[line.stage]}<ToneBadge tone={sv.tone} label={sv.label} hint={sv.hint} />{/if}
                      </div>
                      <div class={line.back ? 'text-success' : ''}>{line.text}</div>
                      {#if bar}<CooldownBar {bar} />{/if}
                      <div class="text-muted-foreground">Ended {clock(c.last_end_ms)} · from {line.basis}</div>
                    </li>
                  {/each}
                </ul>
              {/if}
              <p class="text-muted-foreground">The latest time is firm; the earliest is an estimate, as the two sources disagree on whether a contract can come back sooner.</p>
            </section>

            <section class={cn('grid content-start gap-1.5', w3('@min-[1400px]/tele:col-start-3 @min-[1400px]/tele:row-span-2 @min-[1400px]/tele:row-start-1'))} aria-labelledby="tele-missions-recent">
              <h3 id="tele-missions-recent" class="text-[13px] font-medium">Recent runs</h3>
              {#if recent.length === 0}
                <p class="text-muted-foreground">None finished since the reader started.</p>
              {:else}
                <ol class="grid gap-1" aria-label="Recent runs, newest first">
                  {#each recent as r (r.key)}
                    {@const rv = RESULT_VIEW[r.result]}
                    {@const pay = wallet?.payouts?.[r.key]}
                    <li class="flex flex-wrap items-center gap-x-2 gap-y-0.5 rounded-md border px-2 py-1">
                      <span class="mono text-muted-foreground shrink-0">{clock(r.ended_ms)}</span>
                      <span class="[overflow-wrap:anywhere]">{r.title ?? r.contract ?? 'Contract'}</span>
                      <ToneBadge tone={rv.tone} label={rv.label} hint={rv.hint} />
                      {#if r.shared}<ToneBadge tone="muted" label="Shared" hint="Someone else's contract you joined" />{/if}
                      <span class="flex-1"></span>
                      {#if r.dur_s !== null}<span class="mono">{durationText(r.dur_s)}</span>{/if}
                      {#if pay !== undefined}<span class="mono text-success" title={PAYOUT_RULE}>about {auec(pay, true)}</span>{/if}
                    </li>
                  {/each}
                </ol>
              {/if}
            </section>
          </div>
          <div class={cn('grid content-start gap-4', w3('@min-[1400px]/tele:col-start-2 @min-[1400px]/tele:row-start-2'))}>
            {#if farm && !hidden}<FarmPanel {farm} {now} />{/if}
          </div>
        </div>
      {/if}
    </Card.Content>
  </Card.Root>
</div>
