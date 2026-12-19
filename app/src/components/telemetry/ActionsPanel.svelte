<script lang="ts">
  /**
   * Live telemetry -> Actions: the inputs the game lists as triggerable, by category, with a
   * Press (and for holdable ones a Hold) button. Disabled unless Settings > Advanced > Experimental >
   * "Metrics + actions" is chosen. The dangerous actions (self destruct, eject, power off...) ask
   * every time.
   *
   * Next to an action: the state it changes ("Gear · DOWN"), resolved in Rust from the latest
   * frame and sc-telemetry's action-state map (`telemetry_control_states`, asked about once a
   * second while this panel is on screen, never with each frame). The text is always there; the
   * colour marks a state the pilot does not want (caution), not on/off. "?" marks a group whose
   * field was never seen changing in game; an unknown state reads N/A, neutral. A mode game data
   * says the ship lacks reads e.g. NO MINING and stays pressable. A press shows its answer on the
   * chip for 1.5 s; FAILED on a group with a known issue reads UNSUPPORTED and that group stays
   * N/A for this ship class until Refresh.
   */
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Search from '@lucide/svelte/icons/search';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { telemetryApi, type TelemetryActions, type TelemetryControlStates, type TelemetryControlTone, type TelemetryJson } from '@/lib/contract/telemetry';
  import { toContractError } from '@/lib/contract/client';
  import { controlChip, controlIndex, groupActions, humanName, needsConfirm, pressWord, sequencer, triggerText } from '@/lib/telemetry';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let { raw, connected }: { raw: { [k: string]: TelemetryJson } | null; connected: boolean } = $props();

  let list = $state<TelemetryActions | null>(null);
  let loading = $state(false);
  let query = $state('');
  let holdMs = $state(1000);
  let result = $state<{ ok: boolean; text: string; action: string } | null>(null);
  let pending = $state<{ action: string; hold: number | null; dangerous: boolean } | null>(null);
  let confirmOpen = $state(false);

  const triggersOn = $derived(!!telemetry.status?.settings.enabled && !!telemetry.status?.settings.triggers);
  /** Raw action names only in Developer mode. */
  const devOn = $derived(!!app.settings?.advanced.developer_mode);
  const dangerous = $derived(telemetry.status?.dangerous ?? []);

  // ---- control states ----------------------------------------------------------------------
  let states = $state.raw<TelemetryControlStates | null>(null);
  let root = $state<HTMLDivElement | null>(null);
  let onScreen = $state(false);
  let pageShown = $state(typeof document === 'undefined' || document.visibilityState === 'visible');
  const hasFrame = $derived(raw !== null);
  const ctl = $derived(controlIndex(states));
  const shipClass = $derived(telemetry.frame?.snapshot.ship?.class_name ?? '');
  /** `<ship class>/<group>` the game answered FAILED to (known issue): N/A until Refresh. */
  let parked = $state<string[]>([]);
  /** Press answers shown on the chip for 1.5 s, by action. */
  let feedback = $state<Record<string, { text: string; ok: boolean }>>({});
  const feedbackTimers = new Map<string, ReturnType<typeof setTimeout>>();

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

  // About once a second while on screen with a frame; nothing otherwise.
  $effect(() => {
    if (!(onScreen && pageShown && hasFrame)) {
      states = null;
      return;
    }
    let alive = true;
    let busy = false;
    const poll = async () => {
      if (busy) return;
      busy = true;
      try {
        const s = await telemetryApi.controlStates();
        if (alive) states = s;
      } catch {
        if (alive) states = null;
      } finally {
        busy = false;
      }
    };
    void poll();
    const t = setInterval(poll, 1000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  });

  $effect(() => () => {
    for (const t of feedbackTimers.values()) clearTimeout(t);
    feedbackTimers.clear();
  });

  function showFeedback(action: string, f: { text: string; ok: boolean }) {
    feedback = { ...feedback, [action]: f };
    const old = feedbackTimers.get(action);
    if (old) clearTimeout(old);
    feedbackTimers.set(
      action,
      setTimeout(() => {
        const rest = { ...feedback };
        delete rest[action];
        feedback = rest;
        feedbackTimers.delete(action);
      }, 1500),
    );
  }

  function chipOf(action: string) {
    const c = ctl.byAction.get(action);
    const g = c ? ctl.groups.get(c.group) : undefined;
    return controlChip(c, g, !!c && parked.includes(`${shipClass}/${c.group}`));
  }

  const chipClass: Record<TelemetryControlTone, string> = {
    lit: 'border-foreground/40 text-foreground',
    muted: 'border-border text-muted-foreground',
    na: 'border-dashed border-border text-muted-foreground',
    warn: 'border-warning/60 text-warning',
    crit: 'border-destructive/60 text-destructive',
    caution: 'border-warning bg-warning/10 text-warning',
  };

  /** Loads can overlap (the switch and the connection flip quickly): only the latest one counts. */
  const loads = sequencer();

  async function load() {
    const n = loads.next();
    loading = true;
    try {
      const l = await telemetryApi.actions();
      if (loads.latest(n)) {
        list = l;
        parked = [];
      }
    } catch (e) {
      if (loads.latest(n)) result = { ok: false, text: toContractError(e).message, action: '' };
    } finally {
      if (loads.latest(n)) loading = false;
    }
  }

  // Again when the switch changes or the game connects (the list is empty until you spawn).
  $effect(() => {
    void triggersOn;
    void connected;
    void load();
  });

  const groups = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const acts = (list?.actions ?? []).filter((a) => !q || a.action_name.includes(q) || a.category.includes(q) || humanName(a.action_name).toLowerCase().includes(q));
    return groupActions(acts);
  });
  const count = $derived(list?.actions.length ?? 0);

  async function send(action: string, hold: number | null, confirmed: boolean) {
    const r = await telemetryApi.trigger({ action, hold_ms: hold, confirmed });
    if (r.refused?.reason === 'needs_confirm') {
      pending = { action, hold, dangerous: true };
      confirmOpen = true;
      return;
    }
    result = { ...triggerText(r), action };
    const c = ctl.byAction.get(action);
    const known = !!(c && ctl.groups.get(c.group)?.known_issue);
    if (c && known && r.outcome?.status === 'FAILED') {
      const key = `${shipClass}/${c.group}`;
      if (!parked.includes(key)) parked = [...parked, key];
    }
    showFeedback(action, pressWord(r, known));
  }

  function press(action: string, hold: number | null) {
    if (needsConfirm(action, dangerous, telemetry.confirmed)) {
      pending = { action, hold, dangerous: dangerous.includes(action) };
      confirmOpen = true;
      return;
    }
    void send(action, hold, false).catch((e) => (result = { ok: false, text: toContractError(e).message, action }));
  }

  async function confirmed() {
    const p = pending;
    if (!p) return;
    if (!p.dangerous) telemetry.confirmed = true;
    await send(p.action, p.hold, true);
  }
</script>

<Card.Root aria-labelledby="tele-actions" bind:ref={root}>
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
        Pressing is off. Choose "Metrics + actions" under <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={() => ((app.settingsSection = 'experimental'), app.go('settings'))}>Settings → Advanced → Experimental</button> to use these buttons.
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
      <Button variant="ghost" size="sm" disabled={loading} onclick={load}><RefreshCw class={cn(loading && 'animate-spin')} aria-hidden="true" /> Refresh</Button>
    </div>
    {#if list?.error}<p class="text-warning text-[12px]">The game did not answer: {list.error}</p>{/if}
    {#if states && count > 0}
      <p id="tele-actions-legend" class="text-muted-foreground text-[12px]">
        States come from the game's live data. Amber marks a state you usually do not want; "?" marks one not yet seen changing in game (inferred from the action's name).{states.stale ? ' No recent frame: states read NO DATA.' : ''}{states.caps_known ? '' : ' No game data for this ship yet, so modes it lacks are not labelled.'}
      </p>
    {/if}
    {#if count === 0}
      <p class="text-muted-foreground text-[12px]">{list?.source === 'none' ? 'Start reading the game to see its actions.' : 'The game lists its actions once you have spawned (and only with its trigger setting on).'}</p>
    {:else}
      <div class="grid gap-3">
        {#each groups as g (g.category)}
          <section aria-label={humanName(g.category)}>
            <h3 class="eyebrow text-muted-foreground mb-1">{humanName(g.category)}</h3>
            <ul class="grid items-start gap-1 @min-[420px]/actions:grid-cols-2 @min-[700px]/actions:grid-cols-3">
              {#each g.actions as a (a.action_name)}
                {@const chip = chipOf(a.action_name)}
                {@const fb = feedback[a.action_name]}
                {@const danger = dangerous.includes(a.action_name)}
                {@const noteId = `tele-act-note-${a.action_name}`}
                <li class="flex flex-wrap items-center gap-2 rounded-md border px-2 py-1">
                  <div class="min-w-32 flex-1 basis-32">
                    <div class={cn('text-[13px] [overflow-wrap:anywhere]', danger && 'text-destructive')} title={devOn ? a.action_name : undefined}>{humanName(a.action_name)}</div>
                    {#if devOn}<div class="mono text-muted-foreground text-[11px] [overflow-wrap:anywhere]">{a.action_name}</div>{/if}
                    {#if chip?.note}<p id={noteId} class="text-muted-foreground line-clamp-2 text-[11px] [overflow-wrap:anywhere]" title={chip.note}>{chip.note}</p>{/if}
                  </div>
                  {#if fb}
                    <span class={cn('mono inline-flex max-w-full items-center rounded-full border px-2 text-[11px] font-medium [overflow-wrap:anywhere]', fb.ok ? 'border-success/50 text-success' : 'border-warning/60 text-warning')} aria-live="polite">{fb.text}</span>
                  {:else if chip}
                    <span
                      class={cn('mono inline-flex max-w-full items-center gap-1 rounded-full border px-2 text-[11px] font-medium [overflow-wrap:anywhere]', chipClass[chip.tone])}
                      title={chip.unverified ? 'Not yet seen changing in game: inferred from the action\'s name.' : undefined}
                      aria-describedby={[chip.note ? noteId : '', chip.unverified ? 'tele-actions-legend' : ''].filter(Boolean).join(' ') || undefined}
                    >
                      {#if chip.tone === 'caution' || chip.tone === 'warn' || chip.tone === 'crit'}<TriangleAlert class="size-3 shrink-0" aria-hidden="true" />{/if}
                      <span><span class="sr-only">Now{' '}</span>{chip.text}</span>
                      {#if chip.unverified}<span class="text-muted-foreground" aria-label="(not verified in game)">?</span>{/if}
                    </span>
                  {/if}
                  <Button size="xs" variant={danger ? 'destructive' : 'outline'} disabled={!triggersOn} onclick={() => press(a.action_name, null)}>Press</Button>
                  {#if a.holdable}
                    <Button size="xs" variant="outline" disabled={!triggersOn} onclick={() => press(a.action_name, Math.max(1, Math.min(10000, Math.round(holdMs) || 1000)))}>Hold</Button>
                  {/if}
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      </div>
    {/if}
    <p class="text-[12px]" aria-live="polite">
      {#if result}<span class={result.ok ? 'text-success' : 'text-warning'}>{result.action ? `${humanName(result.action)}: ` : ''}{result.text}</span>{/if}
    </p>
  </Card.Content>
</Card.Root>

<ActionDialog
  bind:open={confirmOpen}
  title={pending?.dangerous ? `${humanName(pending.action)}?` : 'Press game inputs from the app?'}
  description={pending?.dangerous
    ? `This presses ${humanName(pending.action)} in your game now. It cannot be undone there.`
    : `This presses ${pending ? humanName(pending.action) : 'the action'} in your game now, as if you pressed the key. Further presses this session go straight through.`}
  confirmLabel={pending?.hold ? `Hold ${pending.hold} ms` : 'Press'}
  busyLabel="Pressing…"
  destructive={!!pending?.dangerous}
  onconfirm={confirmed}
/>
