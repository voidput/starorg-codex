<script lang="ts">
  /**
   * Settings -> Add-ons -> Live telemetry -> Alerts and sounds -> Notifications (docs/user-guide.md#live-telemetry):
   * alerts over the live frames (low fuel, shields, hull, G, health, oxygen...). Their own
   * choice, Off by default: Metrics never turns them on. In app = toasts and the screen's Alerts
   * panel; In app + sound adds sounds: a choice per severity, per rule and per Game.log event,
   * volumes, Mute and own sound files (sounds/TelemetrySoundsSection.svelte;
   * docs/plans/specs/alert-sounds.md). A rule's own sound may be a bundled voice pack's recorded
   * line ("Recorded voice"), whatever the callout voice. Each rule can be switched off, and a threshold rule's
   * threshold and every cooldown changed; the changes live in config.toml. Alerts are checked
   * only while a stream runs (the Live telemetry screen is open).
   */
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import { Button } from '@/components/ui/button';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Input } from '@/components/ui/input';
  import Segmented from '@/components/common/Segmented.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { toContractError } from '@/lib/contract/client';
  import type { TelemetryAlertRule, TelemetryAlertSettings, TelemetryNotifications, TelemetryRuleOverride, TelemetrySoundChoice } from '@/lib/contract/telemetry';
  import { NOTIFICATION_MODES, fromShown, isChanged, ruleMatches, ruleTitle, severityLabel, severityTone, thresholdText, toShown, unitSuffix, withOverride } from '@/lib/telemetryAlerts';
  import TelemetrySoundsSection from '@/components/settings/sounds/TelemetrySoundsSection.svelte';
  import SoundChoiceSelect from '@/components/settings/sounds/SoundChoiceSelect.svelte';
  import { choiceLabel, ruleChoice, voiceComboTone, withRuleChoice } from '@/lib/soundPlan';
  import { packNameOf, soundIndex } from '@/lib/packSounds';
  import { packs } from '@/lib/stores/packs.svelte';
  import { cn } from '@/lib/utils';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import StreamLink from '@/components/settings/sounds/StreamLink.svelte';
  import { applyScope, forStream, isApart, linked, SCOPE_SAYS, SOUND_SCOPES, streamCount, type SoundScope } from '@/lib/streamSounds';
  import { overlay } from '@/lib/stores/overlay.svelte';
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';

  let more = $state(false);

  let { enabled, page = false }: { enabled: boolean; /** On its own page (Designer > Notifications): the rules open, with a search. */ page?: boolean } = $props();
  let find = $state('');
  /** The rules list, open or folded. Kept here: a plain `open={page}` was written again on every
   *  save (the summary's count changes), which folded the list under the switch just used. */
  // svelte-ignore state_referenced_locally
  let rulesOpen = $state(page);

  $effect(() => {
    if (!telemetryAlerts.view) void telemetryAlerts.load();
  });

  const v = $derived(telemetryAlerts.view);
  const s = $derived(v?.settings ?? null);
  let error = $state<string | null>(null);

  const rules = $derived((v?.rules ?? []).filter((r) => !page || ruleMatches(r, find)));

  const MODES = NOTIFICATION_MODES;

  async function save(next: TelemetryAlertSettings) {
    error = null;
    try {
      await telemetryAlerts.save(next);
    } catch (e) {
      error = toContractError(e).message;
    }
  }

  const setMode = (m: TelemetryNotifications) => s && m !== s.notifications && void save({ ...s, notifications: m });
  const patch = (r: TelemetryAlertRule, p: Partial<TelemetryRuleOverride> | null) => s && void save(withOverride(s, r, p));
  /** Default: the rule's overrides and its own sound both go. */
  const restore = (r: TelemetryAlertRule) => s && void save({ ...withOverride(s, r, null), sounds: applyScope(s.sounds, withRuleChoice(s.sounds, r.id, null), scope) });
  const setSound = (r: TelemetryAlertRule, c: TelemetrySoundChoice | null) => s && shown && void save({ ...s, sounds: applyScope(s.sounds, withRuleChoice(shown, r.id, c), scope) });

  // Whose sounds an edit changes: this PC's and the stream's together, or one of them (lib/streamSounds.ts).
  let picked = $state<SoundScope>('both');
  const scope = $derived<SoundScope>(overlay.available ? picked : 'both');
  const onStream = $derived(scope === 'stream');
  /** The sounds the rows show: under Stream, what the stream plays. */
  const shown = $derived(s ? (onStream ? forStream(s.sounds) : s.sounds) : null);
  const apart = $derived(s ? streamCount(s.sounds) : 0);
  const link = (what: string | null) => s && void save({ ...s, sounds: linked(s.sounds, what) });
  $effect(() => overlay.watch());
  const playing = $derived(overlay.status?.enabled ? overlay.status.views.filter((x) => x.widgets.alerts && x.sound.play) : []);
  /** Why the stream makes no sound now, or cannot be tested; null: an open overlay plays them. */
  const streamOff = $derived(
    playing.length === 0
      ? 'No stream overlay plays alert sounds yet: turn on "Play alert sounds in the overlay" under Overlays & screens > Stream overlay.'
      : playing.every((x) => x.connected.pages === 0)
        ? 'No overlay with sounds is open in OBS now, so there is nothing to test on.'
        : null,
  );
  const streamTest = (rule: string) => void overlay.testAlert(null, rule);
  const fileNames = $derived(Object.fromEntries((telemetryAlerts.library?.files ?? []).map((f) => [f.id, f.name])));

  function num(text: string): number | null {
    const n = Number(text.trim().replace(',', '.'));
    return text.trim() === '' || !Number.isFinite(n) ? null : n;
  }

  function setThreshold(r: TelemetryAlertRule, text: string) {
    const n = num(text);
    if (n === null) return (error = `${r.id}: the threshold is a number.`);
    const value = fromShown(r, n);
    if (value === r.threshold) return;
    // A new threshold keeps the default's re-arm gap (the backend moves it with the value).
    patch(r, { value, rearm: null });
  }

  function setCooldown(r: TelemetryAlertRule, text: string) {
    const n = num(text);
    if (n === null || n < 0) return (error = `${r.id}: the cooldown is a number of seconds.`);
    if (n !== r.cooldown_s) patch(r, { cooldown_s: n });
  }
</script>

<div class="grid gap-2" id="telemetry-notifications">
  <div class="flex flex-wrap items-center gap-3">
    <span class="text-[13px] font-medium">Notifications</span>
    {#if s}
      <Segmented ariaLabel="Live telemetry notifications" size="sm" options={MODES} value={s.notifications} disabled={telemetryAlerts.busy} onchange={setMode} />
    {/if}
  </div>
  <p class="text-muted-foreground text-xs">
    Low fuel, shields down, hull, high G, oxygen and missile warnings while Live telemetry is open.
    <DetailsToggle controls="tele-alerts-more" bind:open={more} />
  </p>
  <DetailsPanel id="tele-alerts-more" open={more}>
    <p>Also shield faces, health and proximity warnings. A separate choice, off unless you turn it on: Metrics alone never shows or plays an alert. In app shows a toast and the Alerts panel on the Live telemetry page; In app + sound adds a sound per alert (Sounds, below).</p>
    <p>Off tells you nothing. Your own screens (Cockpit) still light up while a warning holds; a rule switched off under Rules reads "Alert switched off" there.</p>
    {#if !enabled}<p>They are checked only while Live telemetry is on and its screen is open.</p>{/if}
  </DetailsPanel>
  {#if v && s && s.notifications === 'in_app_sound'}
    {#if overlay.available}
      <div class="grid gap-1.5" data-sound-scope>
        <div class="flex flex-wrap items-center gap-3">
          <span class="text-[13px] font-medium">Change sounds for</span>
          <Segmented ariaLabel="Whose sounds a change counts for" size="sm" options={SOUND_SCOPES} value={scope} onchange={(x) => (picked = x)} />
          {#if apart}
            <span class="text-muted-foreground text-xs">{apart} {apart === 1 ? 'sound differs' : 'sounds differ'} on stream</span>
            <Button variant="ghost" size="xs" class="pointer-coarse:h-11" disabled={telemetryAlerts.busy} title="Drop the stream's own sounds: it plays what this PC plays" onclick={() => link(null)}>Use my sounds for all</Button>
          {/if}
        </div>
        <p class="text-muted-foreground text-xs">{SCOPE_SAYS[scope]}</p>
        {#if onStream}
          <p class="text-muted-foreground text-xs">Tones and recorded voices reach the stream; your own sound files, added packs and this computer's voice play as a tone there. If OBS also records your desktop audio, viewers hear this PC's sounds too: leave this app out of that capture.</p>
          {#if streamOff}<p class="text-warning text-xs" role="status">{streamOff}</p>{/if}
          {#if overlay.error}<p class="text-destructive text-xs" role="alert">{overlay.error}</p>{/if}
        {/if}
      </div>
    {/if}
    <TelemetrySoundsSection view={v} {scope} onstreamtest={streamTest} streamTestOff={streamOff} onerror={(m) => (error = m)} />
  {/if}
  {#if page && s && s.notifications !== 'in_app_sound'}
    <p class="text-[13px]">{s.notifications === 'off' ? 'Alerts are off.' : 'Alerts show without a sound.'} Choose <b class="font-medium">In app + sound</b> to pick what each one plays.</p>
  {/if}
  {#if v && s}
    <details class="rounded-md border px-3 py-2 text-[12px]" bind:open={rulesOpen}>
      <summary class="cursor-pointer font-medium">{page ? 'Alerts' : 'Rules'} ({v.rules.filter((r) => r.enabled).length} of {v.rules.length} on)</summary>
      <p class="text-muted-foreground mt-1.5">Each rule fires once when its condition starts, never on what holds when a stream starts or a ship appears, and again only after its cooldown. "Unverified" rules are reasonable guesses not yet seen in a recording.</p>
      {#if page}
        <Input class="mt-2 h-8 max-w-sm text-[13px] pointer-coarse:h-11" type="search" bind:value={find} placeholder="Find an alert: fuel, shield, missile…" aria-label="Find an alert" />
        {#if !rules.length}<p class="mt-2" role="status">No alert matches "{find.trim()}".</p>{/if}
      {/if}
      <!-- Its width comes from the page, never from the longest sound name in a list. -->
      <ul class={cn('mt-2 grid grid-cols-1 gap-1.5 [contain:inline-size]', page && 'xl:grid-cols-2')} aria-label="Alert rules">
        {#each rules as r (r.id)}
          {@const th = thresholdText(r)}
          {@const snd = shown ? ruleChoice(shown, r.id, r.severity, r.sound !== null) : null}
          {@const dflt = r.sound !== null ? (shown ?? s.sounds)[r.severity] : ({ kind: 'silent' } as const)}
          <li class="grid grid-cols-1 gap-1 rounded-md border px-2 py-1.5">
            <div class="flex flex-wrap items-center gap-2">
              <Checkbox id={`rule-${r.id}`} checked={r.enabled} disabled={telemetryAlerts.busy || onStream} title={onStream ? 'Turns the alert off everywhere: change it under Both or My sounds. For the stream alone, pick Silent.' : undefined} onCheckedChange={(c) => patch(r, { enabled: c === true })} aria-label={`Alert ${r.id}`} />
              <label for={`rule-${r.id}`} class={cn('cursor-pointer', page ? 'text-[13px] font-medium' : 'mono')} title={page ? r.id : undefined}>{page ? ruleTitle(r.id) : r.id}</label>
              <ToneBadge tone={severityTone(r.severity)} label={severityLabel(r.severity)} />
              {#if !r.verified}<ToneBadge tone="muted" label="Unverified" />{/if}
              <span class="flex-1"></span>
              <Button variant="ghost" size="xs" class="pointer-coarse:h-11 pointer-coarse:min-w-11" disabled={!r.enabled || s.notifications === 'off' || (onStream && !!streamOff)} onclick={() => (onStream ? streamTest(r.id) : void telemetryAlerts.test(r.id))} title={onStream ? (streamOff ?? 'Show and play this alert once in your stream overlays') : 'Show (and play) this alert once'}><Volume2 aria-hidden="true" /> Test</Button>
              {#if !onStream && (isChanged(r) || snd?.own)}<Button variant="ghost" size="xs" class="pointer-coarse:h-11 pointer-coarse:min-w-11" onclick={() => restore(r)} title="Back to the default"><RotateCcw aria-hidden="true" /> Default</Button>{/if}
            </div>
            <p class="text-muted-foreground">{r.description}</p>
            <div class="flex flex-wrap items-center gap-2">
              {#if r.threshold !== null && !onStream}
                <label for={`th-${r.id}`}>Threshold</label>
                <Input id={`th-${r.id}`} class="h-6 w-20 font-mono text-[12px]" inputmode="decimal" value={String(toShown(r, r.threshold))} disabled={telemetryAlerts.busy} onchange={(e: Event) => setThreshold(r, (e.currentTarget as HTMLInputElement).value)} />
                <span class="text-muted-foreground">{unitSuffix(r)} {th}</span>
              {/if}
              {#if !onStream}
              <span class="inline-flex items-center gap-2">
              <label for={`cd-${r.id}`}>Cooldown</label>
              <Input id={`cd-${r.id}`} class="h-6 w-16 font-mono text-[12px]" inputmode="decimal" value={String(r.cooldown_s)} disabled={telemetryAlerts.busy} onchange={(e: Event) => setCooldown(r, (e.currentTarget as HTMLInputElement).value)} />
              <span class="text-muted-foreground">s</span>
              </span>
              {/if}
              {#if s.notifications === 'in_app_sound' && snd}
                <span class="inline-flex max-w-full min-w-0 flex-wrap items-center gap-2">
                <label for={`snd-${r.id}`}>Sound</label>
                <SoundChoiceSelect
                  stream={onStream}
                  id={`snd-${r.id}`}
                  label={`Sound of ${r.id}`}
                  value={snd.own ? snd.choice : null}
                  defaultLabel={`Default (${choiceLabel(dflt, fileNames, soundIndex(packs.status), (id) => packNameOf(packs.status, id))})`}
                  rule={r.id}
                  comboTone={voiceComboTone(snd.own ? snd.choice : null, dflt, r.severity)}
                  tones={v.tones}
                  files={(telemetryAlerts.library?.files ?? []).filter((f) => !onStream || (snd.choice.kind === 'file' && snd.choice.file === f.id))}
                  disabled={telemetryAlerts.busy}
                  onchange={(c) => setSound(r, c)}
                />
                {#if isApart(s.sounds, `rule:${r.id}`)}<StreamLink name={ruleTitle(r.id)} stream={onStream} disabled={telemetryAlerts.busy} onlink={() => link(`rule:${r.id}`)} />{/if}
                </span>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    </details>
  {/if}
  {#each v?.warnings ?? [] as w (w)}<p class="text-warning text-[12px]">Saved change skipped: {w}</p>{/each}
  {#if error}<p class="text-destructive text-[12px]" role="alert">{error}</p>{/if}
</div>
