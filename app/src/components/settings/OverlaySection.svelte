<script lang="ts">
  /**
   * Stream overlay (OBS) card (docs/plans/specs/obs-overlay.md), on its own page,
   * Overlays & screens > Stream overlay (anchor `stream-overlay`). Every shipped
   * build has it (the app's `overlay` cargo feature, in `default`): the switch (off by default)
   * and port, the overlays (presets and custom copies) with what each shows, its privacy
   * switches and Copy OBS URL / Copy URL with options / Copy size, sample data, Test alert,
   * "Play alert sounds in the overlay" (overlays with alerts), Add to OBS with the by-hand steps
   * (OverlayObsSetup) and the privacy notes. In a build without the feature (`--no-default-features`)
   * it is one line saying so; nothing is read or listening.
   *
   * Look also edits the overlay's cosmetics (size, corner, theme, plate opacity, scale, when data
   * stops, on foot, no contract): each change saves through `overlay.update`; a typed number is
   * brought inside the range the app accepts first (`cosmeticNumber`), and a refusal from the
   * app shows under the fields. "Your handle" has no switch: nothing serves a handle today.
   *
   * State: the one shared overlay store (`overlay`, kept fresh while this card shows); only the
   * typed port and the selected overlay are this card's own.
   */
  import { onMount } from 'svelte';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import SetupLink from '@/components/common/SetupLink.svelte';
  import { Input } from '@/components/ui/input';
  import SelectField from '@/components/common/SelectField.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import OverlayObsSetup from '@/components/settings/OverlayObsSetup.svelte';
  import type { Accent, Corner, Cosmetics, OverlayAlertFilter, OverlayMinSeverity, OverlayStatus, OverlayWidgets, Style } from '@/lib/contract/overlay';
  import { CORNER_OPTIONS, cosmeticNumber, PendingNumbers, emptyApplies, footApplies, HIDE_SHOW_OPTIONS, NUMBER_FIELDS, overlayBadge, PRIVACY_SWITCHES, STALE_OPTIONS, THEME_OPTIONS } from '@/lib/overlayCard';
  import { COSMETIC_RANGE, type NumericCosmetic } from '@/lib/overlay/options';
  import { overlay } from '@/lib/stores/overlay.svelte';

  /** `page`: alone on its own page (Overlays & screens > Stream overlay), which has the title. */
  let { page = false }: { page?: boolean } = $props();

  onMount(() => overlay.watch());

  let port = $state('');
  let filled = false;
  let selected = $state('ship-bar');
  let copied = $state<string | null>(null);
  $effect(() => {
    const s = overlay.status;
    if (!s || filled || !s.available) return;
    filled = true;
    port = String(s.port);
  });

  /** "Your handle" is not offered (nothing serves it); the stored value is left as it is. */
  const PRIVACY = PRIVACY_SWITCHES;

  const SEVERITIES: [OverlayMinSeverity, string][] = [
    ['info', 'Info and up'],
    ['warn', 'Warning and up'],
    ['critical', 'Critical only'],
  ];
  const CATEGORIES: { key: Exclude<keyof OverlayAlertFilter, 'min_severity'>; label: string; hint: string }[] = [
    { key: 'ship', label: 'Ship', hint: 'Fuel, shields, hull, quantum arrival.' },
    { key: 'combat', label: 'Combat', hint: 'Down, died, a corpse nearby, CrimeStat (with the CrimeStat switch).' },
    { key: 'mission', label: 'Missions', hint: 'Contract and refinery job ready.' },
    { key: 'session', label: 'Session', hint: 'Server, ping and connection; Leaving armistice only with Location on.' },
  ];
  const alertsUpdate = (id: string, alerts: Partial<OverlayAlertFilter>) => overlay.update({ id, widgets: null, cosmetics: null, privacy: null, alerts });
  /** The app's refusal of the last Look change of one overlay, shown under its fields (while it is the card's current error). */
  let lookError = $state<{ id: string; text: string } | null>(null);
  /** A typed number brought inside its range: which field, and what was saved. */
  let numberNote = $state<{ id: string; key: NumericCosmetic; text: string } | null>(null);
  /** Numbers sent and not answered yet (compared with the last sent value, not the saved one). */
  const pending = new PendingNumbers();
  async function lookUpdate(id: string, cosmetics: Partial<Cosmetics>) {
    lookError = null;
    const ok = await overlay.update({ id, widgets: null, cosmetics, privacy: null, alerts: null });
    if (!ok && overlay.error) lookError = { id, text: overlay.error };
    return ok;
  }
  /** Another overlay picked, or this one reset: its notes go. */
  function clearNotes(id?: string) {
    numberNote = null;
    lookError = null;
    if (id) pending.clear(id);
  }
  function pick(id: string) {
    if (id === selected) return;
    clearNotes();
    selected = id;
  }
  function resetView(id: string) {
    clearNotes(id);
    void overlay.reset(id);
  }
  function setNumber(id: string, key: NumericCosmetic, el: HTMLInputElement, saved: number) {
    const { value, clamped } = cosmeticNumber(key, el.value);
    const [lo, hi] = COSMETIC_RANGE[key];
    const f = NUMBER_FIELDS.find((x) => x.key === key)!;
    if (value === null) {
      el.value = String(saved);
      numberNote = { id, key, text: `${f.label} takes a whole number from ${lo} to ${hi}; kept ${saved}.` };
      return;
    }
    el.value = String(value);
    numberNote = clamped ? { id, key, text: `${f.label} goes from ${lo} to ${hi} ${f.unit}; set to ${value}.` } : null;
    if (!pending.shouldSend(id, key, value, saved)) return;
    pending.send(id, key, value);
    void lookUpdate(id, { [key]: value }).finally(() => pending.settled(id, key, value));
  }
  const STYLES: [Style, string][] = [
    ['graphic', 'Graphic'],
    ['text', 'Text'],
  ];
  const ACCENTS: [Accent, string][] = [
    ['default', 'Overlay colours'],
    ['maker', 'Ship maker'],
  ];
  /** An overlay that draws the ship (the accent follows its maker). */
  const shipWidget = (w: OverlayWidgets) => w.bar || w.shields || w.hull_fuel || w.speed;

  const view = $derived(overlay.status?.views.find((v) => v.id === selected) ?? overlay.status?.views[0] ?? null);
  const freeSlot = (s: OverlayStatus) => ['custom-1', 'custom-2', 'custom-3', 'custom-4'].find((id) => !s.views.some((v) => v.id === id)) ?? null;
  const sensitiveAny = $derived(overlay.status?.views.flatMap((v) => v.sensitive) ?? []);

  async function copy(what: string, text: string) {
    if (!(await overlay.copy(text))) return;
    copied = what;
    setTimeout(() => (copied === what ? (copied = null) : null), 2000);
  }
  /** The title takes focus when Settings jumps here (as every Settings card's title). */
  const titleCls = 'focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2';
  const save = (enabled: boolean) => overlay.configure(enabled, Number(port));
</script>

{#snippet choice<V extends string>(label: string, options: [V, string][], current: V, pick: (v: V) => void)}
  <div class="flex flex-wrap items-center gap-1" role="group" aria-label={label}>
    <span class="text-muted-foreground mr-1">{label}</span>
    {#each options as [v, text] (v)}
      <Button size="sm" variant={current === v ? 'secondary' : 'ghost'} aria-pressed={current === v} onclick={() => current !== v && pick(v)}>{text}</Button>
    {/each}
  </div>
{/snippet}

<Card.Root id="stream-overlay" aria-labelledby={page ? 'page-title' : 'stream-overlay-title'}>
  {#if !page}<Card.Header>
    <Card.Title id="stream-overlay-title" tabindex={-1} class={titleCls}>Stream overlay (OBS)</Card.Title>
    {#if overlay.status?.enabled}<Card.Description>Ship status, alerts, the tracked contract and session stats as a transparent OBS Browser Source, served only on this PC.</Card.Description>{/if}
  </Card.Header>{/if}
  <Card.Content class="grid gap-3 text-[12.5px]">
    {#if overlay.status && !overlay.status.available}
      <p class="text-muted-foreground">Not part of this build.</p>
    {:else if overlay.status}
      {@const s = overlay.status}
      {@const badge = overlayBadge(s)}
      <!-- UI redesign: the switch and its state in one row first, then which overlay; the long notes sit behind "How this works". -->
      <SwitchRow id="overlay-on" label="Stream overlay" hint={s.enabled ? 'Served only on this PC while Live telemetry is on.' : 'Your ship, alerts and contract as an OBS Browser Source, served only on this PC.'} checked={s.enabled} onchange={(v) => void save(v)}>
        {#if s.enabled}
          <div class="flex max-w-[60%] min-w-0 flex-wrap items-center justify-end gap-x-2 gap-y-1 text-right">
            <ToneBadge tone={badge.tone} label={badge.label} />
            <span class="text-muted-foreground">{s.streams} of {s.max_streams} overlay pages open</span>
          </div>
        {/if}
      </SwitchRow>
      {#if page}<SetupLink only="streamOverlay" />{/if}
      <!-- Off: the switch and its line, and an error if it refused. -->
      {#if !s.enabled}
        {#if overlay.error}<p class="text-destructive" role="alert">{overlay.error}</p>{/if}
      {:else}
      {#if s.error}<p class="text-warning">{s.error}</p>{/if}
      {#if s.no_channel}<p class="text-warning" role="status">No game channel to show yet: set one up under Settings > Add-ons > Live telemetry. Or open an overlay in an OBS Browser Source first, then the Live telemetry page: its stream goes on for the overlay after you leave the page, while an OBS source has an overlay open.</p>{/if}
      {#if overlay.error && overlay.error !== lookError?.text}<p class="text-destructive" role="alert">{overlay.error}</p>{/if}
      {#if s.sample}<p class="bg-warning/10 text-warning rounded-md px-3 py-2" role="status">Overlays are showing sample data. It turns itself off after 5 minutes.</p>{/if}
      {#if sensitiveAny.length}<p class="text-warning">Stream overlay shows: {[...new Set(sensitiveAny)].join(', ').replaceAll('_', ' ')}</p>{/if}

      <div class="flex flex-wrap gap-1" role="group" aria-label="Overlays">
        {#each s.views as v (v.id)}
          <Button size="sm" variant={v.id === view?.id ? 'secondary' : 'ghost'} aria-pressed={v.id === view?.id} onclick={() => pick(v.id)}>
            {v.name}{v.connected.pages ? ` (${v.connected.pages})` : ''}
          </Button>
        {/each}
      </div>

      {#if view}
        <!-- Keyed by overlay: inputs (and a value typed but not yet sent) never carry over to another overlay. -->
        {#key view.id}
        <section class="grid gap-2 rounded-lg border p-3" aria-label={view.name}>
          <div class="flex flex-wrap items-center gap-2">
            <h3 class="text-[14px] font-semibold">{view.name}</h3>
            <span class="text-muted-foreground mono">{view.size}</span>
            {#if view.changed}<span class="text-muted-foreground">changed</span>{/if}
          </div>
          <p>Shows: {view.shows.join(', ')}</p>
          <p class="mono text-muted-foreground break-all">{view.url}</p>
          <div class="flex flex-wrap gap-2">
            <Button size="sm" onclick={() => void copy('url', view.url)}>{copied === 'url' ? 'Copied' : 'Copy OBS URL'}</Button>
            <Button size="sm" variant="outline" onclick={() => void copy('opts', view.url_with_options)}>{copied === 'opts' ? 'Copied' : 'Copy URL with options'}</Button>
            <Button size="sm" variant="outline" onclick={() => void copy('size', view.size.replace(' x ', 'x'))}>{copied === 'size' ? 'Copied' : 'Copy size'}</Button>
            <Button size="sm" variant="outline" disabled={!view.widgets.alerts || view.connected.pages === 0} title={view.connected.pages === 0 ? 'Open the overlay in OBS first: a test alert is shown only on open pages.' : undefined} onclick={() => void overlay.testAlert(view.id)}>Test alert</Button>
            {#if !view.custom && freeSlot(s)}<Button size="sm" variant="ghost" onclick={() => void overlay.duplicate(view.id, freeSlot(s)!)}>Duplicate as custom</Button>{/if}
            {#if view.changed || view.custom}<Button size="sm" variant="ghost" onclick={() => resetView(view.id)}>{view.custom ? 'Remove' : 'Reset'}</Button>{/if}
          </div>
          <fieldset class="grid gap-2">
            <legend class="mb-1 font-medium">Look</legend>
            <div class="flex flex-wrap items-center gap-1" role="group" aria-label="Style">
              <span class="text-muted-foreground mr-1">Style</span>
              {#each STYLES as [st, text] (st)}
                <Button size="sm" variant={view.cosmetics.style === st ? 'secondary' : 'ghost'} aria-pressed={view.cosmetics.style === st} onclick={() => void lookUpdate(view.id, { style: st })}>{text}</Button>
              {/each}
            </div>
            <p class="text-muted-foreground">Graphic: gauges, segmented bars and a shield diagram in a frame. Text: labels and values with thin bars.</p>
            {#if shipWidget(view.widgets)}
              <div class="flex flex-wrap items-center gap-1" role="group" aria-label="Frame colours">
                <span class="text-muted-foreground mr-1">Frame colours</span>
                {#each ACCENTS as [ac, text] (ac)}
                  <Button size="sm" variant={view.cosmetics.accent === ac ? 'secondary' : 'ghost'} aria-pressed={view.cosmetics.accent === ac} onclick={() => void lookUpdate(view.id, { accent: ac })}>{text}</Button>
                {/each}
              </div>
              {#if view.cosmetics.style === 'graphic' && (view.widgets.bar || view.widgets.shields)}<p class="text-muted-foreground">Four shield faces read Front, Back, Left and Right, each on its side of your ship. A ship with another number of faces reads F1, F2, ... clockwise from the top, because the game's order for those is not known.</p>{/if}
              {#if view.cosmetics.accent === 'maker'}<p class="text-warning">Ship maker: the frames take the colour and shape of your ship's maker (the gauges keep their own colours), so viewers can tell who built your ship. Maker colours pulled from the game by AdobeWan AVS.</p>{/if}
            {/if}
            <SwitchRow id="overlay-{view.id}-anim" size="sm" label="Motion" hint="A few LOW pulses, a flash when a shield face is hit, alerts sliding in. Also off when the system asks for less motion." checked={view.cosmetics.anim === 'on'} onchange={(on) => void lookUpdate(view.id, { anim: on ? 'on' : 'off' })} />
            <div class="flex flex-wrap items-end gap-x-3 gap-y-2" data-overlay-size>
              {#each NUMBER_FIELDS.map((f) => ({ ...f, lo: COSMETIC_RANGE[f.key][0], hi: COSMETIC_RANGE[f.key][1] })) as f (f.key)}
                <label class="grid gap-1 text-[12px]" for="overlay-{view.id}-{f.key}">
                  <span>{f.label} <span class="text-muted-foreground">{f.unit}, {f.lo}–{f.hi}</span></span>
                  <Input
                    id="overlay-{view.id}-{f.key}"
                    class="mono h-8 w-28"
                    type="number"
                    inputmode="numeric"
                    min={f.lo}
                    max={f.hi}
                    step={1}
                    value={view.cosmetics[f.key]}
                    aria-describedby={numberNote?.id === view.id && numberNote.key === f.key ? `overlay-${view.id}-number-note` : undefined}
                    onchange={(e: Event & { currentTarget: HTMLInputElement }) => setNumber(view.id, f.key, e.currentTarget, view.cosmetics[f.key])}
                  />
                </label>
              {/each}
            </div>
            {#if numberNote && numberNote.id === view.id}<p id="overlay-{view.id}-number-note" class="text-warning" role="status">{numberNote.text}</p>{/if}
            <p class="text-muted-foreground">Width and Height are the layout box: enter the same numbers in the OBS source. Plate opacity 0 draws no plate (outlined text).</p>
            <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
              <div class="flex flex-wrap items-center gap-1">
                <span class="text-muted-foreground mr-1">Corner</span>
                <SelectField id="overlay-{view.id}-corner" ariaLabel="Corner" options={CORNER_OPTIONS} value={view.cosmetics.corner} onchange={(c: Corner) => void lookUpdate(view.id, { corner: c })} />
              </div>
              {@render choice('Theme', THEME_OPTIONS, view.cosmetics.theme, (t) => void lookUpdate(view.id, { theme: t }))}
            </div>
            {@render choice('When data stops', STALE_OPTIONS, view.cosmetics.stale, (v) => void lookUpdate(view.id, { stale: v }))}
            {#if footApplies(view.widgets)}{@render choice('On foot', HIDE_SHOW_OPTIONS, view.cosmetics.foot, (v) => void lookUpdate(view.id, { foot: v }))}{/if}
            {#if emptyApplies(view.widgets)}{@render choice('No contract', HIDE_SHOW_OPTIONS, view.cosmetics.empty, (v) => void lookUpdate(view.id, { empty: v }))}{/if}
            <p class="text-muted-foreground">When data stops: hide the overlay, or keep it dimmed.{footApplies(view.widgets) ? ' On foot: hide the ship bar, or show health and oxygen.' : ''}{emptyApplies(view.widgets) ? ' No contract: hide the tracker, or say "No tracked contract".' : ''}</p>
            {#if lookError && lookError.id === view.id && overlay.error === lookError.text}<p class="text-destructive" role="alert">{lookError.text}</p>{/if}
          </fieldset>
          <fieldset class="grid gap-1">
            <legend class="mb-1 font-medium">What this overlay may show</legend>
            {#each PRIVACY as p (p.key)}
              <SwitchRow id="overlay-{view.id}-{p.key}" size="sm" label={p.label} hint={p.hint} checked={view.privacy[p.key]} onchange={(on) => void overlay.update({ id: view.id, widgets: null, cosmetics: null, privacy: { [p.key]: on }, alerts: null })} />
            {/each}
          </fieldset>
          {#if view.widgets.alerts}
            <fieldset class="grid gap-1">
              <legend class="mb-1 font-medium">Alerts in this overlay</legend>
              <div class="flex flex-wrap gap-1" role="group" aria-label="Lowest severity shown">
                {#each SEVERITIES as [sev, text] (sev)}
                  <Button size="sm" variant={view.alerts.min_severity === sev ? 'secondary' : 'ghost'} aria-pressed={view.alerts.min_severity === sev} onclick={() => void alertsUpdate(view.id, { min_severity: sev })}>{text}</Button>
                {/each}
              </div>
              {#each CATEGORIES as c (c.key)}
                <SwitchRow id="overlay-{view.id}-alerts-{c.key}" size="sm" label={c.label} hint={c.hint} checked={view.alerts[c.key]} onchange={(on) => void alertsUpdate(view.id, { [c.key]: on })} />
              {/each}
              <SwitchRow
                id="overlay-{view.id}-sound"
                size="sm"
                label="Play alert sounds in the overlay"
                hint="Off by default. Viewers hear the tones and recorded voice lines these alerts play, as picked under Alerts and sounds. Only an alert this overlay shows makes a sound."
                checked={view.sound.play}
                onchange={(on) => void overlay.update({ id: view.id, widgets: null, cosmetics: null, privacy: null, alerts: null, sound: { play: on } })}
              />
              {#if view.sound.play}
                <ul class="text-muted-foreground grid list-disc gap-1 pl-5" data-overlay-sound-notes>
                  <li>In OBS, tick <b>Control audio via OBS</b> on this Browser Source, so OBS mixes the sounds into your stream (Add to OBS below ticks it for you). Set the level in OBS's Audio Mixer.</li>
                  <li class="text-warning">The app window on this PC plays the same sounds. If OBS also captures your desktop audio, viewers hear every alert twice. Mute one of them: <b>Mute sounds</b> on the Live telemetry page silences the app and the overlay keeps playing, or turn this switch off.</li>
                  <li>Two overlays with sounds on, both in your scene, both play every alert: turn this on for one of them only.</li>
                  <li>A spoken alert plays its recorded voice line. Without one, the overlay plays a tone instead: it never uses the computer's own voice. Your own sound files stay on this PC, so the overlay plays the alert's tone for them.</li>
                  <li>Sounds need Notifications set to In app + sound (Settings > Add-ons > Live telemetry > Alerts and sounds). Test alert plays the Hull critical sound.</li>
                </ul>
              {/if}
            </fieldset>
          {/if}
        </section>
        {/key}
        <OverlayObsSetup {view} overlayOn={s.enabled} />
      {/if}

      <div class="flex flex-wrap items-end gap-x-6 gap-y-2">
        <SwitchRow id="overlay-sample" size="sm" label="Sample data" hint="Every overlay shows made-up values instead of the game's." checked={s.sample} onchange={(v) => void overlay.sample(v)} />
        <div class="flex flex-wrap items-end gap-2">
          <label class="grid gap-1 text-[12px]">Port <Input class="h-8 w-24" bind:value={port} inputmode="numeric" /></label>
          <Button size="sm" variant="outline" disabled={Number(port) === s.port} onclick={() => void save(s.enabled)}>Save port</Button>
        </div>
      </div>
      {#if port.trim() !== '' && Number(port) !== s.port}<p class="text-warning">Changing the port changes every OBS URL: paste the new URL into each Browser Source after saving.</p>{/if}
      {/if}
      <details class="group">
        <summary class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 w-fit cursor-pointer rounded-sm outline-none focus-visible:ring-2 pointer-coarse:min-h-11">How this works</summary>
        <div class="mt-2 grid gap-1.5">
          {#if s.enabled && !s.no_channel && s.state === 'listening' && s.streams === 0}<p class="text-muted-foreground">No OBS page is open, so the overlay does not keep the game stream running. It starts the stream when a Browser Source opens an overlay URL, and lets it go 10 seconds after the last one closes.</p>{/if}
          <p class="text-muted-foreground">The overlay runs only on this PC (127.0.0.1): programs on this PC, such as OBS, can read what it serves; other computers cannot reach it. OBS draws it into your stream, so anything you switch on here is visible to everyone watching. The URL holds no password and no private settings, so showing it on stream is safe. Your balance is never shown.</p>
          <p class="text-muted-foreground">The game stream runs for the overlay only while an OBS page is open. Alerts follow your Notifications setting: with Notifications Off, only Test alert shows.</p>
          <p class="text-muted-foreground">To see an overlay yourself, over the running game: <button type="button" class="text-primary focus-visible:ring-ring/60 rounded-sm underline-offset-2 outline-none hover:underline focus-visible:ring-2" onclick={() => app.go('game-overlay')}>Game overlay</button></p>
        </div>
      </details>
      {#if s.enabled}<p class="text-muted-foreground text-[11.5px]">StarOrg Codex is an unofficial Star Citizen fan project, not affiliated with the Cloud Imperium group of companies.</p>{/if}
    {/if}
  </Card.Content>
</Card.Root>
