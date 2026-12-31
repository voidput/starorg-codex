<script lang="ts">
  /**
   * Live telemetry's own settings but its alerts, as sections of its plugin page (Settings >
   * Add-ons > Plugins > Live telemetry; docs/user-guide.md#live-telemetry): Connection, Data and
   * recording, Display window. Off by
   * default. Offered only for a channel whose build is 5.0 or newer (each channel says why
   * not). One choice: Off, Metrics (read only) or Metrics + actions. Metrics writes two lines to
   * that channel's USER.cfg (telemetry and displayinfo, the second never over the user's own
   * value; "Add it" adds a missing one under the same switch), actions a third; the telemetry line
   * is all the game needs (its own setup notes say so). The launcher port variable is optional
   * ("Fix the port", steps with a copy button; the app never sets it), and the page finds the
   * port from the game's own Game.log line. The app reads the game's own service on
   * 127.0.0.1 only. "Record sessions" is a switch of its own (off): it saves streams to the
   * app's data folder for replay, and turning Metrics on never turns it on. Notifications
   * (alerts) are a separate choice in their own card (TelemetryAlertsSection).
   *
   * "Data and recording" groups the other switches, each off by default and each its own
   * choice: "Record sessions", "Read Game.log events" (the channel's own Game.log on this
   * computer, for the Events and Sessions panels) and, under it, "People" (the handles Game.log
   * names, memory only) and "Shard history" (the shards joined, in a file in the app's data
   * folder, with the channel's logbackups read in: the one that writes, so its own switch)
   * and "Missions" (the contracts Game.log names, for the Missions and Mission stats panels;
   * the ended ones saved to the mission history, with the channel's logbackups read in).
   * None changes USER.cfg or sends anything. "Remember passphrase on this PC" (off) keeps a
   * passphrase typed on the Live telemetry page in the system keyring (a private file in the app
   * folder when there is none), with Forget; switching it off forgets every one.
   *
   * The port: a dial candidate after the address the game names in its Game.log. When the log
   * names another port, the Live telemetry page asks which counts; "Keep" there shows here.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Button } from '@/components/ui/button';
  import SetupLink from '@/components/common/SetupLink.svelte';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import Segmented from '@/components/common/Segmented.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import PathText from '@/components/common/PathText.svelte';
  import { toContractError } from '@/lib/contract/client';
  import type { CvarState, TelemetryCfgLine, TelemetryChannel, TelemetryConfigureResult, TelemetrySettings } from '@/lib/contract/telemetry';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { GAMELOG_LOCAL, gamelogNote, passphraseMemoryText, TELEMETRY_LAN, TELEMETRY_LOCAL, telemetryTarget } from '@/lib/telemetry';
  import { lan } from '@/lib/stores/lan.svelte';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { onMount } from 'svelte';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { cn } from '@/lib/utils';
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';
  import DisplayModeSetting from '@/components/settings/DisplayModeSetting.svelte';
  import { followSetting } from '@/lib/stores/follow.svelte';

  import { displayName } from '@/lib/display';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { untrack } from 'svelte';
  import PluginSection from '@/components/settings/plugins/PluginSection.svelte';

  /** `attention`: Live telemetry waits for something here (a channel, a port, a passphrase). */
  let { attention = false }: { attention?: boolean } = $props();

  let introMore = $state(false);
  let stepsOpen = $state(false);

  $effect(() => {
    if (!telemetry.status) void telemetry.load();
  });

  $effect(() => untrack(() => displayWin.watch()));
  /** The display whose window mode is shown: the lowest open one, else the first. */
  const modeSlot = $derived(displayWin.openSlots[0] ?? 1);

  const st = $derived(telemetry.status);
  /** Channels of several installs: each row names its install. */
  const multi = $derived(new Set(st?.channels.map((c) => c.install) ?? []).size > 1);
  const installName = (id: string) => app.overview?.installs.find((i) => i.id === id)?.found_by_label ?? id;
  const offered = $derived(st?.channels.filter((c) => c.offered) ?? []);
  const key = (c: { install: string; channel: string }) => `${c.install}/${c.channel}`;
  /** "Needs 5.0 or newer" is said once under the list, not on every row (the version column shows why). */
  const OLD = /needs 5\.0 or newer/;
  const anyOld = $derived(st?.channels.some((c) => !c.offered && OLD.test(c.reason ?? '')) ?? false);
  /**
   * The channel whose USER.cfg gets the lines: the one picked (kept in the store while the app
   * runs), the streaming one, the one whose USER.cfg has the line, the app's channel, else the
   * first offered.
   */
  const target = $derived<TelemetryChannel | null>(telemetryTarget(offered, telemetry.picked, st?.streaming ?? null, app.targetKey));

  /** The display window's monitor, frame and cockpit live on Cockpits > Display settings. */
  const openDisplayPage = () => app.go('tele-display');
  /** "Follow what I'm doing": one switch for both windows (lib/stores/follow.svelte.ts). */
  let followError = $state<string | null>(null);
  const pickFollow = (on: boolean) => (followError = followSetting.set(on) ? null : 'Not saved: this window cannot store settings.');
  /** The privacy lines say so while LAN view listens (paired devices see the live data). */
  onMount(() => lan.watch());

  /** Another channel picked while on: its USER.cfg gets the lines now, the old one's go. */

  function pick(v: string) {
    telemetry.picked = v;
    if (st?.settings.enabled) void save({});
  }
  let port = $state('');
  const savedPort = $derived(st?.settings.port ?? null);
  $effect(() => {
    if (savedPort !== null) port = String(savedPort);
  });
  let error = $state<string | null>(null);
  /** USER.cfg has another value for a line; the user may replace it. */
  let decision = $state<{ line: string; value: string } | null>(null);

  type Mode = 'off' | 'metrics' | 'actions';
  const MODES: { id: Mode; label: string; hint: string }[] = [
    { id: 'off', label: 'Off', hint: 'Nothing is read and USER.cfg is left as it was.' },
    { id: 'metrics', label: 'Metrics', hint: 'Read only: health, ship, fuel and shields while you play.' },
    { id: 'actions', label: 'Metrics + actions', hint: 'Also buttons that press game inputs for you (lights, landing gear, shields…), only those the game itself lists.' },
  ];
  const mode = $derived<Mode>(!st?.settings.enabled ? 'off' : st.settings.triggers ? 'actions' : 'metrics');
  function setMode(m: Mode) {
    if (m === mode) return;
    void save({ enabled: m !== 'off', triggers: m === 'actions' });
  }

  const connSummary = $derived(!st?.settings.enabled ? 'Off' : [MODES.find((m) => m.id === mode)?.label, target?.channel, `port ${st.settings.port}`].filter(Boolean).join(' · '));
  const dataSummary = $derived.by(() => {
    const x = st?.settings;
    const on = [x?.record && 'recording', x?.gamelog && 'Game.log events', x?.gamelog && x.sessions && 'shard history', x?.gamelog && x.missions && 'missions'].filter(Boolean).join(', ');
    return on ? on[0]!.toUpperCase() + on.slice(1) : 'All off';
  });

  const ref = (c: TelemetryChannel) => ({ install: c.install, channel: c.channel });

  async function save(next: Partial<TelemetrySettings>, replaceOther = false) {
    if (!st) return;
    const settings: TelemetrySettings = { ...st.settings, ...next };
    const wasOn = st.settings.enabled;
    error = null;
    try {
      const r: TelemetryConfigureResult = await telemetry.configure({ target: target ? ref(target) : null, settings, replace_other: replaceOther });
      // Already on: a line added now counts from the next game start.
      if (wasOn && settings.enabled && [r.telemetry_line, r.displayinfo_line, r.triggers_line].some((l) => l?.outcome === 'written')) toast('success', 'USER.cfg line added', 'Restart the game: it reads USER.cfg at start.');
      const ask = [r.telemetry_line, r.triggers_line].find((l) => l?.outcome === 'needs-decision');
      decision = ask ? { line: ask.line, value: ask.value ?? '' } : null;
      for (const w of r.warnings) toast('warning', 'USER.cfg not changed', w);
      if (next.enabled === true && !st.settings.enabled && !ask) toast('success', 'Live telemetry on', 'Reads the game on this PC (127.0.0.1) only. Open it from the sidebar under Live. If the game is running now, restart it: it reads USER.cfg at start.');
      if (next.enabled === false) toast('success', 'Live telemetry off', 'Its USER.cfg lines were taken out again.');
    } catch (e) {
      error = toContractError(e).message;
    }
  }

  function savePort() {
    if (!st) return;
    const n = Number(port);
    if (!Number.isInteger(n) || n < 1024 || n > 65535) {
      error = 'The port is a number from 1024 to 65535.';
      return;
    }
    if (n !== st.settings.port) void save({ port: n });
  }

  let memoryBusy = $state(false);
  /** "Remember passphrase on this PC" on or off, or Forget (`null`). A refusal of the keyring is said plainly. */
  async function setMemory(on: boolean | null) {
    memoryBusy = true;
    error = null;
    try {
      const s = on === null ? await telemetryApi.forgetPassphrases() : await telemetryApi.rememberPassphrase(on);
      telemetry.status = s;
      if (on === null) toast('success', 'Remembered passphrase forgotten');
    } catch (e) {
      // What is kept may have changed all the same: show what is saved now.
      await telemetry.load();
      toast('error', on === true ? 'Passphrase not remembered' : 'Remembered passphrase not removed everywhere', toContractError(e).message);
    } finally {
      memoryBusy = false;
    }
  }

  async function setRecord(on: boolean) {
    error = null;
    try {
      await telemetry.setRecord(on);
      toast('success', on ? 'Record sessions on' : 'Record sessions off', on ? 'Each stream is saved on this computer from its first frame; replay it in Missions & stats > Recordings.' : 'A recording in progress was closed.');
    } catch (e) {
      error = toContractError(e).message;
    }
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      toast('success', 'Copied the launcher steps');
    } catch {
      toast('error', 'Copy failed', 'The clipboard is not available.');
    }
  }

  const lineState: Record<CvarState, { tone: 'success' | 'muted' | 'warning'; label: string }> = {
    set: { tone: 'success', label: 'In USER.cfg' },
    missing: { tone: 'muted', label: 'Not there' },
    'no-file': { tone: 'muted', label: 'No USER.cfg yet' },
    other: { tone: 'warning', label: 'Another value' },
  };
  const LINE_HINTS = ['while Live telemetry is on', 'with it: your fps and frame time (your own value stays)', 'only with Metrics + actions'];
  /** On, and a line it needs is not in USER.cfg (set up by an older version, taken out by hand, a new USER.cfg): one click adds what is missing. */
  const canAdd = (l: TelemetryCfgLine, i: number) => !!st?.settings.enabled && (i < 2 || st.settings.triggers) && (l.state === 'missing' || l.state === 'no-file');
  const lineBadge = (l: TelemetryCfgLine) => (l.state === 'other' ? { ...lineState.other, label: `Set to ${l.value ?? '?'}` } : lineState[l.state]);
</script>

<div class="grid gap-2" id="live-telemetry">
  {#if !st}
    <Skeleton class="h-24 w-full" />
  {:else}
    {#if error}<p class="text-destructive text-[12px]" role="alert">{error}</p>{/if}
    <PluginSection id="telemetry" title="Connection" summary={connSummary} {attention}>
    <div class="grid gap-1.5" id="telemetry-on">
      <div class="flex flex-wrap items-center gap-3">
        <span class="text-[13px] font-medium">Live telemetry</span>
        <Segmented ariaLabel="Live telemetry" size="sm" options={MODES} value={mode} disabled={telemetry.busy || (mode === 'off' && !target)} onchange={setMode} />
      </div>
      <SetupLink only="telemetry" />
      <p class="text-muted-foreground text-xs">Health, ship, fuel and shields while you play, read from the game on this PC. {lan.sharing ? 'LAN view is on: paired devices on your network can view it.' : 'Nothing leaves this PC.'} <DetailsToggle controls="tele-intro-more" bind:open={introMore} /></p>
      <DetailsPanel id="tele-intro-more" open={introMore}>
        <p>{lan.sharing ? TELEMETRY_LAN : TELEMETRY_LOCAL} It reads Star Citizen's own local service on 127.0.0.1, and only while this is on. For game builds 5.0 and newer only.</p>
        <p>Each part is its own choice and off by default; turning one on never turns on another: Metrics or Metrics + actions here, then Record sessions, Read Game.log events (with People, Shard history and Missions) and Notifications below.</p>
      </DetailsPanel>
    </div>
    <div class="grid gap-2 pl-0">
      <ul
        class={cn('grid items-center gap-x-3 gap-y-1 rounded-md border px-3 py-2 text-[12px]', multi ? 'grid-cols-[4rem_minmax(0,10rem)_4rem_max-content_minmax(0,1fr)]' : 'grid-cols-[4rem_4rem_max-content_minmax(0,1fr)]')}
        aria-label="Channels for live telemetry"
      >
        {#each st.channels as c (key(c))}
          <li class="col-span-full grid grid-cols-subgrid items-center justify-items-start">
            <span class="font-medium">{c.channel}</span>
            {#if multi}<span class="text-muted-foreground max-w-full truncate" title={c.install}>{installName(c.install)}</span>{/if}
            <span class="mono text-muted-foreground">{c.game_version ?? '?'}</span>
            {#if c.offered}
              <ToneBadge tone="success" label="Offered" />
              <span class="text-warning">{#if !c.exe_found}No Bin64/StarCitizen.exe to read the schema from.{/if}</span>
            {:else}
              <ToneBadge tone="muted" label="Not offered" />
              <span class="text-muted-foreground">{OLD.test(c.reason ?? '') ? '' : c.reason}</span>
            {/if}
          </li>
        {/each}
      </ul>
      {#if offered.length === 0}
        <p class="text-muted-foreground text-[12px]">None of your channels runs 5.0 or newer yet. When one does (LIVE once it reaches 5.0), you can turn this on for it.</p>
      {:else if anyOld}
        <p class="text-muted-foreground text-[12px]">Live telemetry needs game version 5.0 or newer, so older channels are not offered.</p>
      {/if}
      {#if target && (st.settings.enabled || offered.length > 1)}
        <div class="flex flex-wrap items-center gap-2 text-[12px]">
          <span id="tele-ch">Channel</span>
          <SelectField ariaLabel="Channel whose USER.cfg gets the line" options={offered.map((c) => ({ id: key(c), label: c.channel }))} value={key(target)} onchange={pick} />
          <label for="tele-port" class="ml-2">Port</label>
          <Input
            id="tele-port"
            class="h-7 w-24 font-mono text-[12px]"
            inputmode="numeric"
            bind:value={port}
            onblur={savePort}
            onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && savePort()}
            disabled={telemetry.busy}
          />
          <span class="text-muted-foreground">
            {#if st.port_kept_over !== null}
              Kept over port {st.port_kept_over} that the game's log names (you chose Keep on the Live telemetry page). A new port here asks again.
            {:else}
              Tried after the address the game names in its Game.log; the game's default is 127.0.0.1:2942.
            {/if}
          </span>
        </div>
        <p class="text-muted-foreground text-[12px]">{st.discovery?.launcher_var ?? 'Launcher port variable: shown once Live telemetry is reading the game.'}</p>
        {#if st.discovery?.external_warning}<p class="text-warning text-[12px]" role="alert">{st.discovery.external_warning}</p>{/if}
        <div class="grid gap-1 rounded-md border px-3 py-2 text-[12px]" aria-label="USER.cfg change">
          <div class="text-muted-foreground">What it changes in <PathText path={target.user_cfg} /></div>
          {#each [target.telemetry_line, target.displayinfo_line, target.triggers_line] as l, i (l.line)}
            {@const b = lineBadge(l)}
            <div class="flex flex-wrap items-center gap-2">
              <span class="mono">{l.line}</span>
              <ToneBadge tone={b.tone} label={b.label} />
              <span class="text-muted-foreground">{LINE_HINTS[i]}</span>
              {#if canAdd(l, i)}<Button size="xs" variant="outline" disabled={telemetry.busy} onclick={() => void save({})}>Add it</Button>{/if}
            </div>
          {/each}
          <p class="text-muted-foreground">Taken out again when you switch off (unless you changed it since). Other lines stay as they are. The game reads USER.cfg at start: restart it after a change.</p>
        </div>
      {/if}
      {#if decision}
        <div class="border-warning/40 grid gap-2 rounded-md border px-3 py-2 text-[12px]" role="alert">
          <p>USER.cfg already has <span class="mono">{decision.line.split('=')[0]}= {decision.value}</span>. Replace it with <span class="mono">{decision.line}</span>? Your line comes back when you switch off.</p>
          <div class="flex gap-2">
            <Button size="xs" onclick={() => void save({}, true)}>Replace</Button>
            <Button size="xs" variant="ghost" onclick={() => (decision = null)}>Leave it</Button>
          </div>
        </div>
      {/if}
      {#if st.settings.enabled}
        <div class="grid gap-1 rounded-md border px-3 py-2" id="tele-remember">
          <SwitchRow
            id="tele-remember-pass"
            size="sm"
            label="Remember passphrase on this PC"
            hint="Keeps a passphrase you type on the Live telemetry page for the next time."
            checked={st.passphrase_memory.remember}
            disabled={telemetry.busy || memoryBusy}
            onchange={(v) => void setMemory(v)}
          >
            {#snippet details()}
              <p>Only a passphrase you type on the Live telemetry page; the ones in USER.cfg and the game profile are read where they are. Kept in the system keyring (Windows Credential Manager, the Secret Service on Linux), or in a private file in the app folder when there is no keyring. Tried right after one typed this session.</p>
              <p>Never shown, logged, sent or put in a diagnostics report. Forget, or switching this off, removes it.</p>
            {/snippet}
          </SwitchRow>
          {#if st.passphrase_memory.remember || st.passphrase_memory.saved}
            <div class="flex flex-wrap items-center gap-2 pl-[34px] text-[12px]">
              <span class="text-muted-foreground" role="status">{passphraseMemoryText(st.passphrase_memory)}</span>
              {#if st.passphrase_memory.saved}<Button size="xs" variant="ghost" disabled={memoryBusy} onclick={() => void setMemory(null)}>Forget</Button>{/if}
            </div>
          {/if}
        </div>
        {#if st.settings.triggers}
          <p class="text-muted-foreground text-[12px]">The game reads this setting when it starts. If it was already running when you chose Metrics + actions, restart it before the buttons work.</p>
          <p class="text-muted-foreground text-[12px]">Presses are sent at once; self destruct, eject, emergency exit and power off ask every time.</p>
          <p class="text-warning flex items-start gap-1.5 text-[12px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> A press acts in your game at once, as if you pressed the key. Use it only while you can see the game.</p>
        {/if}
        <div class="grid gap-1.5" id="tele-fix-port">
          <div class="flex flex-wrap items-center gap-2 text-[12px]">
            <span class="font-medium">Fix the port (optional, {st.help_os === 'windows' ? 'Windows' : 'Linux'})</span>
            <span class="text-muted-foreground">Rarely needed: only when other programs hold 2942 to 2945 all; then use a free port (for example 2950) in place of 2942. The app does not change the launcher for you.</span>
            <DetailsToggle controls="tele-steps" label="Show steps" bind:open={stepsOpen} />
            <Button variant="ghost" size="xs" onclick={() => copy(st.env_help)}><Copy aria-hidden="true" /> Copy steps</Button>
          </div>
          <DetailsPanel id="tele-steps" open={stepsOpen} class="border-l-0 bg-transparent p-0">
            <pre class="mono bg-background/60 text-foreground max-h-72 overflow-auto rounded-md border p-3 text-[12px] leading-relaxed whitespace-pre-wrap">{st.env_help}</pre>
          </DetailsPanel>
        </div>
      {/if}
    </div>
    </PluginSection>
    {#if st.settings.enabled}
      <PluginSection title="Data and recording" summary={dataSummary}>
        <div class="grid gap-1.5" role="group" aria-label="Data and recording" id="tele-more">
          <p class="text-muted-foreground text-[12px]">Each off until you turn it on.</p>
          <SwitchRow
            id="tele-record"
            size="sm"
            label="Record sessions"
            hint="Saves each live stream so you can replay it in Missions & stats > Recordings."
            checked={st.settings.record}
            disabled={telemetry.busy}
            onchange={(v) => void setRecord(v)}
          >
            {#snippet details()}<p>4 frames a second, in the app's data folder. 20 recordings and 256 MB at most; the oldest go first. Storage and help shows them. Never sent anywhere.</p>{/snippet}
          </SwitchRow>
          <SwitchRow
            id="tele-gamelog"
            size="sm"
            label="Read Game.log events"
            hint="Adds where you are, your shard, quantum travel and deaths to Live telemetry."
            checked={st.settings.gamelog}
            disabled={telemetry.busy}
            onchange={(v) => void save({ gamelog: v, people: v ? st.settings.people : false, sessions: v ? st.settings.sessions : false, missions: v ? st.settings.missions : false })}
          >
            {#snippet details()}<p>While the Live telemetry page is open, follows this channel's Game.log: where you are, the shard you are on, quantum travel, ships nearby, deaths and respawns. Read only, nothing is written. {gamelogNote(lan.sharing)}</p>{/snippet}
          </SwitchRow>
          <SwitchRow
            id="tele-people"
            size="sm"
            class="pl-[34px]"
            label="People"
            hint="Also lists the player names Game.log mentions, in memory only."
            checked={st.settings.gamelog && st.settings.people}
            disabled={telemetry.busy || !st.settings.gamelog}
            onchange={(v) => void save({ people: v })}
          >
            {#snippet details()}<p>Crew, party, and players in ship kills near you. Kept in memory only, never written to a file, the Activity log or a diagnostics report, and never looked up online. {GAMELOG_LOCAL}</p>{/snippet}
          </SwitchRow>
          <SwitchRow
            id="tele-sessions"
            size="sm"
            class="pl-[34px]"
            label="Shard history"
            hint="Keeps a list of the shards you join, on this PC."
            checked={st.settings.gamelog && st.settings.sessions}
            disabled={telemetry.busy || !st.settings.gamelog}
            onchange={(v) => void save({ sessions: v })}
          >
            {#snippet details()}<p>Region, times and why you left; never a server address, session id or player name. Kept in the app's data folder, with the older logs in this channel's logbackups folder read in (the newest 40). 2000 rows at most; Storage and help shows it and can clear it. {gamelogNote(lan.sharing)}</p>{/snippet}
          </SwitchRow>
          <SwitchRow
            id="tele-missions"
            size="sm"
            class="pl-[34px]"
            label="Missions"
            hint="Follows the contracts you accept, finish or lose, for the Missions panels."
            checked={st.settings.gamelog && st.settings.missions}
            disabled={telemetry.busy || !st.settings.gamelog}
            onchange={(v) => void save({ missions: v })}
          >
            {#snippet details()}
              <p>Accepted, shared by someone else, completed, failed, abandoned or withdrawn. The Missions panel shows the open ones, cooldowns, this session's earnings and server health; Mission stats sums up the history.</p>
              <p>Each contract that ends is saved as one row in a small file on this PC, and older logs in logbackups are read in once (Storage and help counts it and can clear it). The game's mission ids, contract titles (a title can name a player) and money are never saved; titles and wallet changes stay in memory for this session only.</p>
              <p>Game data has no time limits for contracts yet, so an open contract ends only when Game.log ends it, when you leave the server, or after 12 hours. {gamelogNote(lan.sharing)}</p>
            {/snippet}
          </SwitchRow>
        </div>
      </PluginSection>
      <PluginSection title="Cockpit display" summary={followSetting.on ? "Follows what you're doing" : 'Window mode and following'}>
        {#key modeSlot}<DisplayModeSetting label={modeSlot === 1 ? undefined : `Cockpit display, ${displayName(modeSlot)}`} slot={modeSlot}>
          {#snippet more()}<Button size="xs" variant="link" class="h-auto p-0 text-[12px]" onclick={openDisplayPage}>Monitor, sets and more: Cockpits > Display settings <ArrowRight aria-hidden="true" /></Button>{/snippet}
        </DisplayModeSetting>{/key}
        <div class="grid gap-1 rounded-md border px-3 py-2" id="tele-follow" data-setting-row>
          <SwitchRow
            id="tele-follow-switch"
            size="sm"
            label="Follow what I'm doing"
            hint="When what you do in game changes, the Live telemetry page goes back to Now, once the window has been left alone for 10 seconds. Off by default; the same switch as in Cockpits > Display settings."
            checked={followSetting.on}
            onchange={pickFollow}
          />
          {#if followError}<span class="text-destructive text-[12px]" role="alert">{followError}</span>{/if}
        </div>
      </PluginSection>
    {/if}
  {/if}
</div>
