<script lang="ts">
  /**
   * Settings -> Add-ons -> Live telemetry -> Notifications -> Sounds (docs/plans/specs/alert-sounds.md), shown
   * with "In app + sound": what each severity plays (a rule's own choice sits on its row in Rules),
   * this PC's volumes, Mute and "critical only" (sound only: toasts and the Alerts panel stay),
   * which window plays, the callout voice (this computer's or a bundled voice pack, grouped by
   * category; an explicit pack is marked), the user's own sound files and the Game.log events'
   * sounds (silent unless picked). Every control is a native input: keyboard and screen readers work, and they are 44 px
   * tall on a touch screen.
   */
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash-2';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import SoundChoiceSelect from './SoundChoiceSelect.svelte';
  import type { AlertSeverity, TelemetryAlerts, TelemetrySoundChoice, TelemetrySoundSettings } from '@/lib/contract/telemetry';
  import { canSpeak } from '@/lib/alertSound';
  import { durationText, SEVERITIES, toneInstead, toneInsteadText, withEventChoice } from '@/lib/soundPlan';
  import { severityLabel, severityTone } from '@/lib/telemetryAlerts';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import { DEFAULT_VOICE, SYSTEM_VOICE, voiceGroups, voicePack } from '@/lib/voicePacks';
  import PackVoiceOptions from './PackVoiceOptions.svelte';
  import { effectiveVoiceIn } from '@/lib/soundPlan';
  import { soundIndex, voiceSelectValue } from '@/lib/packSounds';
  import { packs } from '@/lib/stores/packs.svelte';

  let { view, onerror }: { view: TelemetryAlerts; onerror: (m: string | null) => void } = $props();

  const s = $derived(view.settings.sounds);
  const busy = $derived(telemetryAlerts.busy);
  const lib = $derived(telemetryAlerts.library);
  const files = $derived(lib?.files ?? []);
  let libError = $state<string | null>(null);

  $effect(() => {
    if (!telemetryAlerts.library) void telemetryAlerts.loadLibrary();
  });

  async function save(next: TelemetrySoundSettings) {
    onerror(null);
    try {
      await telemetryAlerts.saveSounds(next);
    } catch (e) {
      onerror(e instanceof Error ? e.message : String((e as { message?: string })?.message ?? e));
    }
  }

  const setSeverity = (sev: AlertSeverity, c: TelemetrySoundChoice | null) => c && void save({ ...s, [sev]: c });
  const setEvent = (kind: string, c: TelemetrySoundChoice | null) => void save(withEventChoice(s, kind, c ?? { kind: 'silent' }));

  /** A severity's Test plays a rule of that severity with no choice of its own (its real alert). */
  function sample(sev: AlertSeverity): string | null {
    return view.rules.find((r) => r.severity === sev && r.enabled && r.sound !== null && !(r.id in s.rules))?.id ?? null;
  }

  // Volume sliders: shown while dragging, saved on release.
  let draft = $state<{ key: 'volume' | 'tone_volume' | 'speech_volume'; v: number } | null>(null);
  const VOLUMES = [
    { key: 'volume', label: 'Volume', hint: 'Everything below' },
    { key: 'tone_volume', label: 'Tones and own sounds', hint: 'Of the volume' },
    { key: 'speech_volume', label: 'Spoken callouts', hint: 'Of the volume' },
  ] as const;
  const shown = (k: (typeof VOLUMES)[number]['key']) => (draft?.key === k ? draft.v : s[k]);

  async function add() {
    libError = await telemetryAlerts.importSound();
  }
  async function rename(id: string, name: string) {
    libError = await telemetryAlerts.renameSound(id, name);
    if (libError) names++;
  }
  /** Alerts that play it go back to their default sound (the backend saves that). */
  async function remove(id: string) {
    libError = await telemetryAlerts.deleteSound(id);
  }

  packs.ensure();
  /** Packs added in Settings -> Add-ons with their sounds on. */
  const idx = $derived(soundIndex(packs.status));
  const usesSpeech = $derived([s.info, s.warn, s.critical, ...Object.values(s.rules), ...Object.values(s.events)].some((c) => c.kind === 'speech' || c.kind === 'tone_speech' || c.kind === 'voice' || c.kind === 'tone_voice'));
  let speechOk = $state(true);
  $effect(() => {
    if (!usesSpeech) return;
    speechOk = canSpeak();
    // Chromium and WebView2 often list no voice until they have loaded them.
    const synth = globalThis.speechSynthesis;
    const again = () => (speechOk = canSpeak());
    synth?.addEventListener?.('voiceschanged', again);
    return () => synth?.removeEventListener?.('voiceschanged', again);
  });

  /** With no speech voice here: the alerts that speak without a recorded line (they play a tone instead). */
  const instead = $derived(usesSpeech && !speechOk ? toneInstead(s, view.rules, idx) : null);
  /** Never nothing while something speaks and no voice is here: the counts, or the plain line. */
  const insteadText = $derived(usesSpeech && !speechOk ? toneInsteadText(instead) : null);

  // Callout voice: this computer's or a bundled pack (`null` = the default, saved as a pick once changed).
  const voice = $derived(effectiveVoiceIn(s.voice, idx));
  const shownVoice = $derived(voiceSelectValue(s.voice, idx, voice));
  const groups = voiceGroups();
  const chosen = $derived(voicePack(voice));
  const added = $derived(idx.packs[voice] ?? null);
  let voiceNote = $state<string | null>(null);
  const voiceLabel = (id: string) => (id === SYSTEM_VOICE ? "This computer's voice" : (voicePack(id)?.name ?? idx.packs[id]?.name ?? id));
  async function testVoice() {
    voiceNote = await telemetryAlerts.previewVoice(voice, added ? Object.keys(added.sounds)[0] ?? null : undefined);
  }

  const kb = (n: number) => (n >= 1024 * 1024 ? `${(n / 1024 / 1024).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);
  const silenceText = { muted: 'Sounds are muted, so the test was silent (the toast still showed).', 'critical-only': 'Only critical alerts play sound, so the test was silent.', volume: 'The volume is 0, so the test was silent.', 'no-plan': '' } as const;
  const BTN = 'pointer-coarse:h-11 pointer-coarse:min-w-11';
  /** A switch row: the whole row (label included) is the target, 44 px on a touch screen. */
  const ROW = 'pointer-coarse:min-h-11 pointer-coarse:items-center';
  const full = $derived(lib !== null && files.length >= lib.max_files);
  /** Bumped after a refused rename, so the name inputs show the saved names again. */
  let names = $state(0);
</script>

<section class="grid gap-3 rounded-md border px-3 py-2.5 text-[12px]" aria-labelledby="tele-sounds-h" data-telemetry-sounds>
  <h4 id="tele-sounds-h" class="text-[13px] font-medium">Sounds</h4>

  <div class="grid gap-1.5">
    <SwitchRow id="tele-sound-mute" size="sm" class={ROW} label="Mute" hint="No sound at all. Toasts and the Alerts panel still show." checked={s.muted} disabled={busy} onchange={(on) => void save({ ...s, muted: on })} />
    <SwitchRow id="tele-sound-critical" size="sm" class={ROW} label="Critical alerts only" hint="Info and warning alerts, and Game.log events, stay silent." checked={s.critical_only} disabled={busy} onchange={(on) => void save({ ...s, critical_only: on })} />
    <SwitchRow
      id="tele-sound-display"
      size="sm"
      class={ROW}
      label="Play sounds in the display window"
      hint="While the display window is open it plays the sounds and this window stays silent; closed, this window plays them. Never both."
      checked={s.display}
      disabled={busy}
      onchange={(on) => void save({ ...s, display: on })}
    />
  </div>

  <fieldset class="grid grid-cols-[auto_1fr_3rem] items-center gap-x-3 gap-y-1.5" disabled={busy}>
    <legend class="mb-1 font-medium">Volume on this PC</legend>
    {#each VOLUMES as vol (vol.key)}
      <div class="col-span-3 grid grid-cols-subgrid items-center pointer-coarse:min-h-11">
        <label for="tele-vol-{vol.key}">{vol.label} <span class="text-muted-foreground">({vol.hint.toLowerCase()})</span></label>
        <input
          id="tele-vol-{vol.key}"
          type="range"
          class="accent-primary h-2 min-w-0 cursor-pointer pointer-coarse:h-11"
          min="0"
          max="100"
          step="5"
          value={shown(vol.key)}
          aria-valuetext="{shown(vol.key)} percent"
          oninput={(e) => (draft = { key: vol.key, v: Number(e.currentTarget.value) })}
          onchange={(e) => {
            const v = Number(e.currentTarget.value);
            draft = null;
            void save({ ...s, [vol.key]: v });
          }}
        />
        <span class="mono text-right" aria-hidden="true">{shown(vol.key)}%</span>
      </div>
    {/each}
  </fieldset>

  <div class="grid gap-1.5" data-callout-voice>
    <div class="flex flex-wrap items-center gap-2">
      <label for="tele-voice" class="font-medium">Callout voice</label>
      <select
        id="tele-voice"
        class="border-input bg-background text-foreground focus-visible:ring-ring h-8 max-w-full min-w-0 rounded-md border px-2 text-[12px] focus-visible:ring-2 focus-visible:outline-none pointer-coarse:h-11"
        value={shownVoice}
        disabled={busy}
        aria-describedby="tele-voice-hint"
        onchange={(e) => {
          voiceNote = null;
          void save({ ...s, voice: e.currentTarget.value });
        }}
      >
        <option value={SYSTEM_VOICE}>This computer's voice{SYSTEM_VOICE === DEFAULT_VOICE ? ' (default)' : ''}</option>
        {#each groups as g (g.category)}
          <optgroup label={g.label}>
            {#each g.packs as p (p.id)}
              <option value={p.id}>{p.name}{p.explicit ? ' (explicit language)' : ''}{p.id === DEFAULT_VOICE ? ' (default)' : ''}</option>
            {/each}
          </optgroup>
        {/each}
        <PackVoiceOptions shown={shownVoice} effective={voice} />
      </select>
      <Button variant="ghost" size="xs" class={BTN} title="Play a line in {voiceLabel(voice)}" onclick={() => void testVoice()}><Play aria-hidden="true" /> Test</Button>
      {#if chosen?.explicit}<span class="text-warning" data-explicit-note>Explicit language</span>{/if}
      {#if voiceNote}<span class="text-warning" role="status">{voiceNote}</span>{/if}
    </div>
    <p id="tele-voice-hint" class="text-muted-foreground">
      Speaks the alerts set to Spoken or tone + spoken, at the Spoken callouts volume.
      {#if chosen}{chosen.name} has recorded lines for {Object.keys(chosen.lines).length} alerts, bundled with the app; the others are spoken by this computer's voice.{:else if added}{added.name} (added in Add-ons) has recorded lines for {Object.keys(added.sounds).length} alerts; the others are spoken by this computer's voice. Its lines play on this computer only (LAN view and the stream overlay use this computer's stand-ins).{:else}Your system's own speech voices; nothing is sent anywhere.{/if}
      A rule can have a recorded voice of its own: pick it in that rule's Sound under Rules.
    </p>
  </div>

  <div class="grid gap-1.5">
    <p class="font-medium">By severity</p>
    <p class="text-muted-foreground">What an alert plays unless its rule has a sound of its own (Rules, below). A rule the rules file gives no tone stays silent until you pick one for it.</p>
    {#each SEVERITIES as sev (sev)}
      {@const ex = sample(sev)}
      <div class="flex flex-wrap items-center gap-2">
        <span class="w-20"><ToneBadge tone={severityTone(sev)} label={severityLabel(sev)} /></span>
        <SoundChoiceSelect id="tele-sound-{sev}" label="{severityLabel(sev)} alerts play" value={s[sev]} tones={view.tones} {files} disabled={busy} onchange={(c) => setSeverity(sev, c)} />
        <Button variant="ghost" size="xs" class={BTN} disabled={!ex} title={ex ? `Play a test alert (${ex})` : 'No rule of this severity uses it'} onclick={() => ex && void telemetryAlerts.test(ex)}><Play aria-hidden="true" /> Test</Button>
        {#if telemetryAlerts.testSilence && telemetryAlerts.testSilence.rule === ex}<span class="text-warning" role="status">{silenceText[telemetryAlerts.testSilence.why]}</span>{/if}
      </div>
    {/each}
  </div>

  <details class="rounded-md border px-2 py-1.5" data-event-sounds>
    <summary class="cursor-pointer font-medium pointer-coarse:py-3">Game.log events ({Object.keys(s.events).length} of {view.event_sounds.length} with a sound)</summary>
    <p class="text-muted-foreground mt-1">Silent unless you pick a sound. Needs "Read Game.log events". Events a rule already watches (refinery work ready, arrivals, joins, deaths...) sound through that rule only. Nothing plays for lines from before the stream started or a log read from its start.</p>
    <ul class="mt-2 grid gap-1.5" aria-label="Game.log event sounds">
      {#each view.event_sounds as e (e.kind)}
        <li class="flex flex-wrap items-center gap-2">
          <label for="tele-ev-{e.kind}" class="min-w-40 flex-1">{e.label}</label>
          <SoundChoiceSelect id="tele-ev-{e.kind}" label="{e.label} plays" value={s.events[e.kind] ?? { kind: 'silent' }} tones={view.tones} {files} disabled={busy} onchange={(c) => setEvent(e.kind, c)} />
          <Button variant="ghost" size="xs" class={BTN} disabled={!(e.kind in s.events)} title="Play it once" onclick={() => void telemetryAlerts.test(`event:${e.kind}`)}><Play aria-hidden="true" /> Test</Button>
        </li>
      {/each}
    </ul>
  </details>

  <details class="rounded-md border px-2 py-1.5" data-sound-library>
    <summary class="cursor-pointer font-medium pointer-coarse:py-3">Your sounds ({files.length}{lib ? ` of ${lib.max_files}` : ''})</summary>
    <p class="text-muted-foreground mt-1">
      WAV, Ogg or MP3, up to {lib ? kb(lib.max_bytes) : '2 MB'} and {lib ? lib.max_duration_ms / 1000 : 10} s. The app copies the file into its own folder, so moving or deleting the original changes nothing; only that copy is played, and it never leaves this PC. If a sound cannot play, its severity's tone plays instead.
    </p>
    {#if files.length}
      <ul class="mt-2 grid gap-1.5" aria-label="Your sounds">
        {#each files as f (f.id)}
          <li class="flex flex-wrap items-center gap-2">
            {#key names}<Input class="h-8 w-48 text-[12px] md:text-[12px] pointer-coarse:h-11" value={f.name} aria-label="Name of {f.name}" maxlength={60} disabled={busy} onchange={(e: Event) => void rename(f.id, (e.currentTarget as HTMLInputElement).value)} />{/key}
            <span class="text-muted-foreground mono">{f.format.toUpperCase()} · {durationText(f.duration_ms)} · {kb(f.bytes)}</span>
            <span class="ml-auto flex items-center gap-2">
            <Button variant="ghost" size="xs" class={BTN} title="Play it" onclick={() => void telemetryAlerts.preview(f.id)}><Play aria-hidden="true" /> Play</Button>
            <ConfirmButton variant="ghost" class={BTN} confirmLabel="Delete? Alerts using it go back to their default" title="Delete it from the app's folder" disabled={busy} onconfirm={() => void remove(f.id)}><Trash aria-hidden="true" /> Delete</ConfirmButton>
            </span>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="mt-2 flex flex-wrap items-center gap-2">
      <Button variant="outline" size="sm" class={BTN} disabled={busy || full} aria-describedby={full ? 'tele-sounds-full' : undefined} onclick={() => void add()}><Plus aria-hidden="true" /> Add a sound file…</Button>
      {#if full && lib}<span id="tele-sounds-full" class="text-muted-foreground">The library is full ({lib.max_files} sounds): delete one to add another.</span>{/if}
      {#if lib}<span class="text-muted-foreground mono truncate" title={lib.path}>{lib.path}</span>{/if}
    </div>
    {#if libError}<p class="text-destructive mt-1" role="alert">{libError}</p>{/if}
  </details>

  {#if insteadText}<p class="text-warning" role="status" data-tone-instead>{insteadText} Pick a voice with recorded lines (Callout voice, or a rule's own Sound) to hear words.</p>{/if}
  {#if telemetryAlerts.fileProblem}<p class="text-warning" role="status">{telemetryAlerts.fileProblem}</p>{/if}
</section>
