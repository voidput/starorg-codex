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
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';

  let more = $state(false);

  let { enabled, page = false }: { enabled: boolean; /** On its own page (Designer > Notifications): the rules open, with a search. */ page?: boolean } = $props();
  let find = $state('');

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
  const restore = (r: TelemetryAlertRule) => s && void save({ ...withOverride(s, r, null), sounds: withRuleChoice(s.sounds, r.id, null) });
  const setSound = (r: TelemetryAlertRule, c: TelemetrySoundChoice | null) => s && void save({ ...s, sounds: withRuleChoice(s.sounds, r.id, c) });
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
    <TelemetrySoundsSection view={v} onerror={(m) => (error = m)} />
  {/if}
  {#if page && s && s.notifications !== 'in_app_sound'}
    <p class="text-[13px]">{s.notifications === 'off' ? 'Alerts are off.' : 'Alerts show without a sound.'} Choose <b class="font-medium">In app + sound</b> to pick what each one plays.</p>
  {/if}
  {#if v && s}
    <details class="rounded-md border px-3 py-2 text-[12px]" open={page}>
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
          {@const snd = s ? ruleChoice(s.sounds, r.id, r.severity, r.sound !== null) : null}
          {@const dflt = r.sound !== null ? s.sounds[r.severity] : ({ kind: 'silent' } as const)}
          <li class="grid grid-cols-1 gap-1 rounded-md border px-2 py-1.5">
            <div class="flex flex-wrap items-center gap-2">
              <Checkbox id={`rule-${r.id}`} checked={r.enabled} disabled={telemetryAlerts.busy} onCheckedChange={(c) => patch(r, { enabled: c === true })} aria-label={`Alert ${r.id}`} />
              <label for={`rule-${r.id}`} class={cn('cursor-pointer', page ? 'text-[13px] font-medium' : 'mono')} title={page ? r.id : undefined}>{page ? ruleTitle(r.id) : r.id}</label>
              <ToneBadge tone={severityTone(r.severity)} label={severityLabel(r.severity)} />
              {#if !r.verified}<ToneBadge tone="muted" label="Unverified" />{/if}
              <span class="flex-1"></span>
              <Button variant="ghost" size="xs" class="pointer-coarse:h-11 pointer-coarse:min-w-11" disabled={!r.enabled || s.notifications === 'off'} onclick={() => void telemetryAlerts.test(r.id)} title="Show (and play) this alert once"><Volume2 aria-hidden="true" /> Test</Button>
              {#if isChanged(r) || snd?.own}<Button variant="ghost" size="xs" class="pointer-coarse:h-11 pointer-coarse:min-w-11" onclick={() => restore(r)} title="Back to the default"><RotateCcw aria-hidden="true" /> Default</Button>{/if}
            </div>
            <p class="text-muted-foreground">{r.description}</p>
            <div class="flex flex-wrap items-center gap-2">
              {#if r.threshold !== null}
                <label for={`th-${r.id}`}>Threshold</label>
                <Input id={`th-${r.id}`} class="h-6 w-20 font-mono text-[12px]" inputmode="decimal" value={String(toShown(r, r.threshold))} disabled={telemetryAlerts.busy} onchange={(e: Event) => setThreshold(r, (e.currentTarget as HTMLInputElement).value)} />
                <span class="text-muted-foreground">{unitSuffix(r)} {th}</span>
              {/if}
              <span class="inline-flex items-center gap-2">
              <label for={`cd-${r.id}`}>Cooldown</label>
              <Input id={`cd-${r.id}`} class="h-6 w-16 font-mono text-[12px]" inputmode="decimal" value={String(r.cooldown_s)} disabled={telemetryAlerts.busy} onchange={(e: Event) => setCooldown(r, (e.currentTarget as HTMLInputElement).value)} />
              <span class="text-muted-foreground">s</span>
              </span>
              {#if s.notifications === 'in_app_sound' && snd}
                <span class="inline-flex max-w-full min-w-0 items-center gap-2">
                <label for={`snd-${r.id}`}>Sound</label>
                <SoundChoiceSelect
                  id={`snd-${r.id}`}
                  label={`Sound of ${r.id}`}
                  value={snd.own ? snd.choice : null}
                  defaultLabel={`Default (${choiceLabel(dflt, fileNames, soundIndex(packs.status), (id) => packNameOf(packs.status, id))})`}
                  rule={r.id}
                  comboTone={voiceComboTone(snd.own ? snd.choice : null, dflt, r.severity)}
                  tones={v.tones}
                  files={telemetryAlerts.library?.files ?? []}
                  disabled={telemetryAlerts.busy}
                  onchange={(c) => setSound(r, c)}
                />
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
