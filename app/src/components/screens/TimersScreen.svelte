<script lang="ts">
  /**
   * Game data > Timers (docs/plans/specs/v21-timers-sounds-links.md 1 and 2): the executive hangars'
   * cycle with its five lights, countdowns started by hand (keycard printers, the mine hole, your
   * own) and the vault door. Every moment comes from Rust (contract/timers.rs) and this PC's clock:
   * no network request, and Live telemetry is not needed. The page counts down each second and
   * asks again when an answer runs out (`refresh_at_ms`), a few seconds after a read that failed, when another window changes a timer and
   * when the window comes back. The words are in lib/timers.ts.
   */
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import SoundChoiceSelect from '@/components/settings/sounds/SoundChoiceSelect.svelte';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Square from '@lucide/svelte/icons/square';
  import Trash from '@lucide/svelte/icons/trash-2';
  import { api, toContractError } from '@/lib/contract/client';
  import { timersApi, type TimerAlertKind, type TimerAlertSwitches, type TimersChange, type TimersView } from '@/lib/contract/timers';
  import type { TelemetrySoundChoice } from '@/lib/contract/telemetry';
  import { CLOSING_LEAD_MAX, MAX_MINUTES, MAX_OFFSET_S, OPENING_LEAD_MAX, TIMER_SWITCHES, askAgainIn, clockLeft, countdownState, countdownText, hangarLine, nextLight, parseMinutes, parseOffset, timingText, vaultLine } from '@/lib/timers';
  import { choiceLabel, ruleChoice, voiceComboTone, withRuleChoice } from '@/lib/soundPlan';
  import { packNameOf, soundIndex } from '@/lib/packSounds';
  import { packs } from '@/lib/stores/packs.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let view = $state.raw<TimersView | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let now = $state(Date.now());
  /** Reads that failed since the last good one: each arms the next try. */
  let failed = $state(0);

  let seq = 0;
  async function load() {
    const mine = ++seq;
    try {
      const v = await timersApi.get();
      if (mine !== seq) return;
      view = v;
      error = null;
      failed = 0;
    } catch (e) {
      if (mine !== seq) return;
      error = toContractError(e).message;
      failed++;
    }
  }

  async function change(req: TimersChange, done: string | null = null): Promise<boolean> {
    if (busy) return false;
    busy = true;
    seq++;
    try {
      view = await timersApi.change(req);
      now = Date.now();
      error = null;
      failed = 0;
      if (done) toast('success', done);
      return true;
    } catch (e) {
      toast('error', 'The timer was not changed', toContractError(e).message);
      void load();
      return false;
    } finally {
      busy = false;
    }
  }

  // Each second: the clocks. At the moment an answer runs out: read again.
  $effect(() => {
    void load();
    const tick = setInterval(() => (now = Date.now()), 1000);
    let off: (() => void) | null = null;
    let gone = false;
    void api
      .onTimers(() => void load())
      .then((f) => (gone ? f() : (off = f)))
      .catch(() => {});
    return () => {
      gone = true;
      clearInterval(tick);
      off?.();
    };
  });
  $effect(() => {
    const wait = askAgainIn(view?.refresh_at_ms ?? null, Date.now(), failed > 0);
    if (wait === null) return;
    const t = setTimeout(() => void load(), wait);
    return () => clearTimeout(t);
  });
  function onShow() {
    if (document.visibilityState === 'visible') {
      now = Date.now();
      void load();
    }
  }

  // ---- Hangar correction ----
  let offsetRaw = $state('');
  const offset = $derived(parseOffset(offsetRaw, MAX_OFFSET_S));
  async function setOffset() {
    if (offset === null) return;
    if (await change({ do: 'offset', seconds: offset }, 'Offset saved')) offsetRaw = '';
  }

  // ---- Countdowns ----
  let ownName = $state('');
  let ownMinutesRaw = $state('');
  const ownMinutes = $derived(parseMinutes(ownMinutesRaw, 1, MAX_MINUTES));
  const owns = $derived(view ? view.countdowns.filter((c) => c.own).length : 0);
  const canAdd = $derived(!!view && ownName.trim().length > 0 && ownMinutes !== null && owns < view.max_own);
  async function addOwn() {
    if (!canAdd || ownMinutes === null) return;
    if (await change({ do: 'add', name: ownName, minutes: ownMinutes })) {
      ownName = '';
      ownMinutesRaw = '';
    }
  }

  // ---- Alerts ----
  const switches = $derived(view?.alerts ?? null);
  function setSwitches(next: Partial<TimerAlertSwitches>) {
    if (!switches) return;
    void change({ do: 'alerts', alerts: { ...switches, ...next } });
  }
  function setLead(key: 'opening_lead_min' | 'closing_lead_min', raw: string, max: number) {
    const n = parseMinutes(raw, 1, max);
    if (n === null) {
      toast('error', 'The warning was not changed', `Give a whole number of minutes from 1 to ${max}.`);
      return;
    }
    setSwitches({ [key]: n });
  }

  // The sound choices are the alert sound settings', by alert id (Settings > Alerts and sounds).
  $effect(() => {
    if (!telemetryAlerts.view) void telemetryAlerts.load();
    if (!telemetryAlerts.library) void telemetryAlerts.loadLibrary();
  });
  packs.ensure();
  const sounds = $derived(telemetryAlerts.view?.settings.sounds ?? null);
  const tones = $derived(telemetryAlerts.view?.tones ?? []);
  const files = $derived(telemetryAlerts.library?.files ?? []);
  const fileNames = $derived(Object.fromEntries(files.map((f) => [f.id, f.name])));
  const idx = $derived(soundIndex(packs.status));
  let soundError = $state<string | null>(null);
  async function setSound(k: TimerAlertKind, c: TelemetrySoundChoice | null) {
    if (!sounds) return;
    soundError = null;
    try {
      await telemetryAlerts.saveSounds(withRuleChoice(sounds, k.id, c));
    } catch (e) {
      soundError = toContractError(e).message;
    }
  }

  const LIGHT = { green: 'bg-success', red: 'bg-destructive', off: 'bg-muted-foreground/30' } as const;
  const LIGHT_WORD = { green: 'green', red: 'red', off: 'dark' } as const;
</script>

<svelte:window onfocus={onShow} />
<svelte:document onvisibilitychange={onShow} />

<div class="grid max-w-[900px] gap-3" data-timers>
  <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">
    The executive hangars' doors, countdowns you start by hand and the vault door, worked out on this computer from its clock. Nothing is sent or fetched, and Live telemetry can stay off.
  </p>

  {#if error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}

  {#if !view}
    {#if !error}<Skeleton class="h-40 w-full" />{/if}
  {:else}
    {#if !view.readable}
      <p class="text-warning text-[12.5px]" role="status">A newer version of the app saved these timers. This version shows the built-in timing and does not change the file.</p>
    {/if}
    {#if view.damaged}
      <p class="text-warning text-[12.5px]" role="status">Your saved timers could not be read, so they start from the built-in timing with nothing running. The old file is kept aside when you change something.</p>
    {/if}

    <Card.Root size="sm" data-timer="hangar">
      <Card.Header>
        <Card.Title>Executive hangars</Card.Title>
        <Card.Description>About 65 minutes open, then 120 minutes closed, over and over.</Card.Description>
      </Card.Header>
      <Card.Content class="grid gap-3">
        <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
          <ToneBadge tone={view.hangar.open ? 'success' : 'destructive'} label={view.hangar.open ? 'Open' : 'Closed'} />
          <p class="mono text-[15px] font-semibold tabular-nums" role="timer" aria-live="off">{hangarLine(view, now)}</p>
        </div>
        <div class="flex flex-wrap items-center gap-3">
          <ol class="flex gap-1.5" aria-label="Hangar lights">
            {#each view.hangar.lights as l, i (i)}
              <li class="size-4 rounded-full {LIGHT[l]}" title="Light {i + 1}: {LIGHT_WORD[l]}"><span class="sr-only">Light {i + 1}: {LIGHT_WORD[l]}</span></li>
            {/each}
          </ol>
          {#if nextLight(view, now) !== null}
            <p class="text-muted-foreground text-[12.5px] tabular-nums">Next light changes in {clockLeft(nextLight(view, now)! - now)}</p>
          {/if}
        </div>
        <p class="text-muted-foreground max-w-[85ch] text-[12.5px]" data-timing={view.hangar.timing.source}>
          {timingText(view.hangar.timing, now)} A server restart can shift the cycle: when the doors open or close in the game, say so here.
        </p>
        <div class="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy || !view.readable} onclick={() => void change({ do: 'just_opened' }, 'The doors opened just now')}>Just opened</Button>
          <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy || !view.readable} onclick={() => void change({ do: 'just_closed' }, 'The doors closed just now')}>Just closed</Button>
          <span class="inline-flex items-center gap-2">
            <label for="timer-offset" class="text-[12.5px]">Offset</label>
            <Input id="timer-offset" class="h-7 w-24 font-mono text-[12px]" inputmode="numeric" placeholder="+30" bind:value={offsetRaw} aria-describedby="timer-offset-hint" onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && void setOffset()} />
            <span class="text-muted-foreground text-[12.5px]">s</span>
            <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy || offset === null || !view.readable} onclick={() => void setOffset()}>Set</Button>
          </span>
          {#if view.hangar.timing.source !== 'built_in'}
            <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy || !view.readable} onclick={() => void change({ do: 'built_in' }, 'Back to the built-in timing')}><RotateCcw aria-hidden="true" /> Built-in timing</Button>
          {/if}
        </div>
        <p id="timer-offset-hint" class="text-muted-foreground text-[12px]">Seconds the doors are ahead of the built-in timing (+) or behind it (-), up to {MAX_OFFSET_S}. Setting it replaces a Just opened or Just closed fix.</p>
      </Card.Content>
    </Card.Root>

    <Card.Root size="sm" data-timer="countdowns">
      <Card.Header>
        <Card.Title>Countdowns</Card.Title>
        <Card.Description>Start one when you take a keycard or set the mine hole going. A finished one stays until you stop it or start it again.</Card.Description>
      </Card.Header>
      <Card.Content class="grid gap-3">
        <ul class="divide-y rounded-md border">
          {#each view.countdowns as c (c.id)}
            {const st = $derived(countdownState(c, now))}
            <li class="flex flex-wrap items-center gap-x-3 gap-y-1.5 px-3 py-2" data-countdown={c.id} data-state={st}>
              <span class="min-w-0 flex-1 basis-56 text-[13px] break-words">{c.name}</span>
              <span class="mono w-24 text-[13px] tabular-nums {st === 'done' ? 'text-success font-semibold' : st === 'idle' ? 'text-muted-foreground' : ''}" role="timer" aria-live="off">{countdownText(c, now)}</span>
              <span class="flex items-center gap-1.5">
                <Button size="sm" variant={st === 'idle' ? 'outline' : 'ghost'} class="pointer-coarse:min-h-11" disabled={busy || !view.readable} onclick={() => void change({ do: 'start', id: c.id })} aria-label="{st === 'idle' ? 'Start' : 'Start again'}: {c.name}">
                  {#if st === 'idle'}<Play aria-hidden="true" /> Start{:else}<RotateCcw aria-hidden="true" /> Again{/if}
                </Button>
                {#if st !== 'idle'}
                  <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy || !view.readable} onclick={() => void change({ do: 'stop', id: c.id })} aria-label="Stop: {c.name}"><Square aria-hidden="true" /> Stop</Button>
                {/if}
                {#if c.own}
                  <ConfirmButton size="sm" variant="ghost" class="pointer-coarse:min-h-11" confirmLabel="Remove" disabled={busy || !view.readable} onconfirm={() => void change({ do: 'remove', id: c.id })} aria-label="Remove: {c.name}"><Trash aria-hidden="true" /></ConfirmButton>
                {/if}
              </span>
            </li>
          {/each}
        </ul>
        <form class="flex flex-wrap items-end gap-2" onsubmit={(e) => (e.preventDefault(), void addOwn())}>
          <span class="grid gap-1">
            <label for="timer-own-name" class="text-[12.5px]">Your own countdown</label>
            <Input id="timer-own-name" class="h-7 w-56 text-[12.5px]" maxlength={40} placeholder="Ship claim" bind:value={ownName} />
          </span>
          <span class="grid gap-1">
            <label for="timer-own-minutes" class="text-[12.5px]">Minutes</label>
            <Input id="timer-own-minutes" class="h-7 w-20 font-mono text-[12px]" inputmode="numeric" placeholder="15" bind:value={ownMinutesRaw} />
          </span>
          <Button type="submit" size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy || !canAdd || !view.readable}><Plus aria-hidden="true" /> Add and start</Button>
          <span class="text-muted-foreground text-[12px]">{owns} of {view.max_own}, 1 to {MAX_MINUTES} minutes each</span>
        </form>
      </Card.Content>
    </Card.Root>

    <Card.Root size="sm" data-timer="vault">
      <Card.Header>
        <Card.Title>Vault door</Card.Title>
        <Card.Description>Open for a minute, then closed for twenty. Press the button when you see it open.</Card.Description>
      </Card.Header>
      <Card.Content class="flex flex-wrap items-center gap-3">
        {#if vaultLine(view, now)}
          <ToneBadge tone={view.vault.open ? 'success' : 'muted'} label={view.vault.open ? 'Open' : 'Closed'} />
          <p class="mono text-[14px] font-semibold tabular-nums" role="timer" aria-live="off">{vaultLine(view, now)}</p>
        {:else}
          <p class="text-muted-foreground text-[12.5px]">Not started.</p>
        {/if}
        <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy || !view.readable} onclick={() => void change({ do: 'vault_opened' })}>It opened just now</Button>
        {#if view.vault.opened_ms !== null}
          <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy || !view.readable} onclick={() => void change({ do: 'vault_clear' })}>Clear</Button>
        {/if}
      </Card.Content>
    </Card.Root>

    {#if switches}
      <Card.Root size="sm" data-timer="alerts">
        <Card.Header>
          <Card.Title>Alerts</Card.Title>
          <Card.Description>Off until you turn them on. They play with Live telemetry off too, through the volume and Mute of Settings > Add-ons > Live telemetry > Alerts and sounds.</Card.Description>
        </Card.Header>
        <Card.Content class="grid gap-2">
          {#each TIMER_SWITCHES as sw (sw.key)}
            <SwitchRow id="timer-alerts-{sw.key}" label={sw.label} hint={sw.hint} checked={switches[sw.key]} disabled={busy || !view.readable} onchange={(on) => setSwitches({ [sw.key]: on })} />
          {/each}
          {#if switches.hangar}
            <div class="flex flex-wrap items-center gap-x-4 gap-y-2 pl-[42px] text-[12.5px]">
              <span class="inline-flex items-center gap-2">
                <label for="timer-lead-open">Warn before the doors open</label>
                <Input id="timer-lead-open" class="h-7 w-16 font-mono text-[12px]" inputmode="numeric" value={String(switches.opening_lead_min)} disabled={busy || !view.readable} onchange={(e: Event) => setLead('opening_lead_min', (e.currentTarget as HTMLInputElement).value, OPENING_LEAD_MAX)} />
                <span class="text-muted-foreground">min</span>
              </span>
              <span class="inline-flex items-center gap-2">
                <label for="timer-lead-close">Warn before they close</label>
                <Input id="timer-lead-close" class="h-7 w-16 font-mono text-[12px]" inputmode="numeric" value={String(switches.closing_lead_min)} disabled={busy || !view.readable} onchange={(e: Event) => setLead('closing_lead_min', (e.currentTarget as HTMLInputElement).value, CLOSING_LEAD_MAX)} />
                <span class="text-muted-foreground">min</span>
              </span>
            </div>
          {/if}
          {#if sounds}
            <details class="mt-1" data-timer-sounds>
              <summary class="cursor-pointer text-[13px] font-medium">Sounds</summary>
              <ul class="mt-2 grid gap-2">
                {#each view.alert_kinds as k (k.id)}
                  {const snd = $derived(ruleChoice(sounds, k.id, k.severity, true))}
                  {const dflt = $derived(ruleChoice({ ...sounds, rules: {} }, k.id, k.severity, true).choice)}
                  <li class="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-[12.5px]" data-timer-sound={k.id}>
                    <label for="timer-snd-{k.id}" class="min-w-0 flex-1 basis-48">{k.label}</label>
                    <SoundChoiceSelect
                      id="timer-snd-{k.id}"
                      label="Sound of {k.label}"
                      value={snd.own ? snd.choice : null}
                      defaultLabel="Default ({choiceLabel(dflt, fileNames, idx, (id) => packNameOf(packs.status, id))})"
                      rule={k.id}
                      comboTone={voiceComboTone(snd.own ? snd.choice : null, dflt, k.severity)}
                      {tones}
                      {files}
                      disabled={telemetryAlerts.busy}
                      onchange={(c) => void setSound(k, c)}
                    />
                    <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" onclick={() => void telemetryAlerts.test(k.id, true)} aria-label="Test: {k.label}"><Play aria-hidden="true" /> Test</Button>
                  </li>
                {/each}
              </ul>
              <p class="text-muted-foreground mt-2 text-[12px]">Recorded voices have no lines for these yet: a spoken callout uses this computer's voice.</p>
              {#if soundError}<p class="text-destructive text-[12px]" role="alert">{soundError}</p>{/if}
            </details>
          {/if}
        </Card.Content>
      </Card.Root>
    {/if}
  {/if}
</div>
