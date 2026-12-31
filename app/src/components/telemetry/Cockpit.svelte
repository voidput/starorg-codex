<script lang="ts">
  /**
   * The Live screen's cockpit (docs/user-guide.md#live-telemetry): one block that is there in
   * every state, so nothing below it remounts when the state changes. Three bodies:
   * - standby (`hero` set, no frame): what the screen waits for, one button at most, and the
   *   three setup steps (USER.cfg line, game running, spawned); on the display window and a
   *   paired device a small PC app to game diagram under the sentence (`diagram`, LinkDiagram);
   * - on foot: warnings, then Health and Oxygen large, heart rate, body temperature, gravity,
   *   and with the buttons on the on-foot controls under them (FootPad: Mobiglas, Flashlight,
   *   Helmet, Starmap, Visor wipe, Inventory, as equal lenses);
   * - in a ship: a header (ship, seat and operator mode, vehicle type and since when, where
   *   from the frame's place with armistice and CrimeStat badges), warnings, the game's ten
   *   lamps, a quantum strip while it has something to say, flight numbers (speed, vertical,
   *   G, peak G, heading, altitude, mode, gear), hull / shields / hydrogen / quantum, the pilot
   *   with food and drink, and the systems as pills with the power switches that read off and
   *   the decoy and noise counts (docs/plans/specs/telemetry-xeon-port.md, package A).
   * - away (package D, `AwayCard`): the game closed, at the main menu or loading: the state, since
   *   when, the last session and four long-term numbers, in place of the empty on-foot body. The
   *   setup standby wins whenever it has an action or a problem (USER.cfg line missing, cannot
   *   read this build, cannot reach the game, stopped); "closed" replaces only the plain waiting
   *   standby with the line set (`awayShown`; the screen passes no `away` otherwise). In an
   *   Arena Commander match the live body stays and a chip names the mode, map, deaths and ships
   *   lost.
   * Another seat reads 0 for the pilot's instruments: those show "unknown" there (`seatView`).
   * Layout follows the screen's `@container/tele` (520px and 860px), not the window. Each value
   * is derived here from the frame and passed on as a primitive. Two more layouts in the style
   * block below: a tall page (portrait window, under 860px) stacks into one column with larger
   * numbers and a taller standby block; a very wide one (1500px and up) gives the flight and
   * pilot columns more room and puts the four ship gauges in one row.
   * The in-ship body ends with the "Ship model" card (`ShipModelCard`, page layout only): the
   * current ship in 3D, closed by default, loading nothing until opened
   * (docs/plans/specs/cockpit-ship-model.md).
   * `layout="strip"` (the telemetry display, a wide and short window such as 2560x720): at 1500px
   * and up the in-ship body is four columns side by side, so it fits the height: status (ship,
   * place, warnings, lamps, quantum), flight, ship (gauges 2x2, boost, faces), pilot and systems.
   * Ship maker theme (docs/plans/specs/maker-theme.md): the card, the flight group and the gauges
   * are `maker-frame`s placed left (flight), center (card, ship gauges) or right (pilot); the
   * frames show only while the theme is on (styles/maker-borders.css).
   * The flight readouts with buttons are one grid (`.ck-readouts-btn`): each pair in a row shares
   * its top and height, labels on one baseline, a value beside a button centred on it.
   * Cockpit buttons (`buttons`, docs/plans/specs/telemetry-interactive-cockpit.md, stage 1.5):
   * the elements that own a switch press it directly (CockpitButton.svelte): the lamp lenses, the
   * Shields gauge, "Turn on" after Shields off and G-safe off, NAV / SCM, the Gear cell and pill,
   * the Lights pill, Peak G's Reset and the Weapons chip of the "Off:" line. One reason line says
   * why none can press (Replay, Link stale, Away, Game actions off...), one `sr-only` status
   * speaks the presses and answers, and the window's control states are read only while the
   * buttons draw (`controls.hold`). Off: every element renders as before.
   * Quantum floor (docs/telemetry-qt-floor.md, lib/cockpit/qtFloor.ts): with the body's estimated
   * floor on the frame (`frame.qt_floor`), the Altitude cell gets one small line ("QT min 3.2 km
   * est." grey in SCM; in NAV amber "↑ 1.4 km to QT est." below it, green "QT clear est." above)
   * and in NAV below the floor the quantum card opens with its "Too low" phase. Hidden on foot,
   * without a body or without the build's game data.
   * During a jump the speed cell shows the travel speed ("212K km/s", lib/cockpit/qtSpeed.ts),
   * marked "est." when derived from the remaining distance (not repeated on the quantum card:
   * its line is full with the destination, arrival and distance).
   * Always: the G-load bar with its peak tick under G, LANDED / GEAR DOWN beside the speed, gear
   * moving drawn as busy, the "Off:" switches as chips, a heading tape (page layout only), and a
   * stale link (`stale`: no new frame for 3 s, or the phone lost its PC) mutes the figures and
   * lamps and says so.
   * Motion (spec 3.4, lib/motion.ts): the bars follow their readings by transform (`meter-fill`),
   * a new standby title rises in; numbers change at once in tabular figures.
   */
  import Ban from '@lucide/svelte/icons/ban';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Circle from '@lucide/svelte/icons/circle';
  import CircleDashed from '@lucide/svelte/icons/circle-dashed';
  import CircleX from '@lucide/svelte/icons/circle-x';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Play from '@lucide/svelte/icons/play';
  import Settings from '@lucide/svelte/icons/settings';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { gunGroups, gunWord } from '@/lib/designer/guns';
  import { Button } from '@/components/ui/button';
  import DialNotes from '@/components/telemetry/DialNotes.svelte';
  import AwayCard from '@/components/telemetry/AwayCard.svelte';
  import LinkDiagram from '@/components/telemetry/LinkDiagram.svelte';
  import type { LinkDiagramView } from '@/lib/linkDiagram';
  import BigGauge from '@/components/telemetry/BigGauge.svelte';
  import LampStrip from '@/components/telemetry/LampStrip.svelte';
  import QuantumStrip from '@/components/telemetry/QuantumStrip.svelte';
  import ShipModelCard from '@/components/telemetry/ShipModelCard.svelte';
  import WarningBand from '@/components/telemetry/WarningBand.svelte';
  import CockpitButton from '@/components/telemetry/controls/CockpitButton.svelte';
  import FootPad from '@/components/telemetry/controls/FootPad.svelte';
  import { CockpitPress, setCockpitPress } from '@/lib/cockpit/cockpitPress.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import type { ArenaInfo, GameLogInjury, TelemetryContext, TelemetryFrame } from '@/lib/contract/telemetry';
  import { injuriesSpoken, injuryShort, injuryTone, injuryWord, reportedText, worstFirst } from '@/lib/injuries';
  import { qtFloorView } from '@/lib/cockpit/qtFloor';
  import { QtSpeedMeter, qtSpeedText } from '@/lib/cockpit/qtSpeed';
  import { DamageTracker, type DamageView } from '@/lib/cockpit/damageFlash';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { shipModelWhat } from '@/lib/shipmodel';
  import { arenaChip, type AwayBlock, type AwayKind } from '@/lib/usage';
  import { POWER_LABEL, altitudeText, annunciators, barScale, faceLabels, fixed, headingText, humanName, isLow, pct, placeText, powerOffText, seatLine, seatView, shieldView, shipLabel, systems, type HeroStep, type StatusHero } from '@/lib/telemetry';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';
  import { rise } from '@/lib/motion';

  let {
    frame,
    context = null,
    hero,
    where,
    starting,
    canStart,
    onstart,
    onsettings,
    layout = 'page',
    away = null,
    arena = null,
    onstats,
    dialNotes = true,
    buttons = false,
    replay = false,
    stale = false,
    diagram = null,
    injuries = null,
    class: className = '',
  }: {
    frame: TelemetryFrame | null;
    /** The live stream's game context (null in a replay). */
    context?: TelemetryContext | null;
    hero: StatusHero | null;
    where: string | null;
    starting: boolean;
    canStart: boolean;
    onstart: () => void;
    /** "Open Settings" in standby; without it (the telemetry display) the button is not shown. */
    onsettings?: () => void;
    /** The dialling notes and passphrase field under the standby (not on a paired device). */
    dialNotes?: boolean;
    /** `page`: the Live screen. `strip`: the telemetry display's wide, short window (four columns when wide). */
    layout?: 'page' | 'strip';
    /** Injuries Game.log reported (worst first); null or empty: nothing is shown. */
    injuries?: GameLogInjury[] | null;
    /** The away body (closed, menu, loading) and its texts; null in the PU, a replay or with no Game.log and no stream. */
    away?: { kind: Exclude<AwayKind, 'arena'>; block: AwayBlock } | null;
    /** This Arena Commander match (the missions fold's), for the header chip. */
    arena?: ArenaInfo | null;
    onstats?: () => void;
    /** The elements press their game actions ("Cockpit buttons"; a phone: its "Allow actions"). */
    buttons?: boolean;
    /** A replay plays: nothing presses. */
    replay?: boolean;
    /** No new frame for 3 s (or the phone lost its PC): figures muted, nothing presses. */
    stale?: boolean;
    /** The standby's link diagram (the display window and a paired device; lib/linkDiagram.ts). */
    diagram?: LinkDiagramView | null;
    class?: string;
  } = $props();

  const heroIcon = { success: CircleCheck, warning: TriangleAlert, info: LoaderCircle, muted: CircleDashed, destructive: CircleX } as const;
  const heroTone = { success: 'text-success', warning: 'text-warning', info: 'text-info', muted: 'text-muted-foreground', destructive: 'text-destructive' } as const;
  const stepIcon = { done: CircleCheck, now: CircleDashed, todo: Circle, problem: TriangleAlert } as const;
  const stepTone: Record<HeroStep['state'], string> = { done: 'text-success', now: 'text-foreground', todo: 'text-muted-foreground', problem: 'text-warning' };
  const HeroIcon = $derived(hero ? heroIcon[hero.tone] : null);
  const steps = $derived(hero && Array.isArray(hero.steps) ? hero.steps : []);

  // ---- Frame values (all primitives) ----
  const snap = $derived(frame?.snapshot ?? null);
  const ship = $derived(snap?.ship ?? null);
  const mode_ = $derived(context?.mode ?? null);
  const warn = $derived(frame ? annunciators(frame.snapshot, frame.raw, mode_) : []);
  const sys = $derived(frame && ship ? systems(frame.raw) : []);

  const health = $derived(snap?.vitals.health ?? null);
  const healthValue = $derived(health === null ? null : health / 100);
  const healthText = $derived(health === null ? '—' : `${Math.round(health)}%`);
  const oxygen = $derived(snap?.vitals.oxygen ?? null);
  const oxygenText = $derived(pct(oxygen));
  const heartText = $derived(fixed(snap?.vitals.heart_rate, 0, 'bpm'));
  const tempText = $derived(fixed(snap?.vitals.body_temperature, 1, '°C'));
  const gravityText = $derived(fixed(snap?.vitals.gravity, 2, 'G'));
  const hunger = $derived(snap?.vitals.hunger ?? null);
  const thirst = $derived(snap?.vitals.thirst ?? null);
  // Game.log's injury notices: last reported, with their age. Their own slow clock: it runs on when frames stop.
  const injuryList = $derived(worstFirst(injuries));
  const INJURY_TICK_MS = 15_000;
  const injured = $derived(injuryList.length > 0);
  let injuryNow = $state(Date.now());
  $effect(() => {
    void injuries;
    if (!injured) return;
    injuryNow = Date.now();
    const t = setInterval(() => (injuryNow = Date.now()), INJURY_TICK_MS);
    return () => clearInterval(t);
  });
  const injuryAge = $derived(reportedText(injuryList, injuryNow));

  // ---- Where and who (frame's place, else the Game.log line; seat and operator mode) ----
  const place = $derived(snap?.place ?? null);
  const placeLine = $derived(placeText(place));
  const armistice = $derived(place?.armistice === true);
  const crime = $derived(snap?.actor?.crime_stat ?? null);
  const seat = $derived(seatLine(context, snap?.actor ?? null));

  const shipName = $derived(shipLabel(ship?.name));
  const className_ = $derived(shipLabel(ship?.class_name));
  /** The game's class name only in Developer mode. */
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  const mode = $derived(ship?.master_mode ?? null);
  const seen = $derived(seatView(snap, mode_));
  const blindText = (v: number | null, text: string) => (seen.blind && v === null ? 'unknown' : text);
  const speedText = $derived(blindText(seen.speed, fixed(seen.speed, 0)));
  const vsiText = $derived(blindText(seen.vsi, fixed(seen.vsi, 1, 'm/s')));
  const gText = $derived(blindText(seen.g, fixed(seen.g, 2)));
  const gPeakText = $derived(fixed(ship?.g_peak, 1));
  const headingText_ = $derived(blindText(seen.heading, headingText(seen.heading)));
  const altText = $derived(altitudeText(ship));
  /** The quantum floor's line under the altitude and the quantum card's "Too low" phase. */
  const qf = $derived(
    qtFloorView({
      altitude: ship?.altitude ?? null,
      floor: frame?.qt_floor ?? null,
      master: ship?.master_mode ?? null,
      operator: snap?.actor?.operator_mode ?? null,
      vehicleType: ship?.vehicle_type ?? null,
      quantum: ship?.quantum ?? null,
      blind: seen.blind,
      noData: frame?.qt_no_data === true,
    }),
  );
  const qfTone = { muted: 'text-muted-foreground', warning: 'text-warning', success: 'text-success' } as const;
  /** A jump's travel speed (the frame's speed keeps the flight speed then); null outside a jump. */
  const qtMeter = new QtSpeedMeter();
  const qtSpeed = $derived.by(() => {
    const q = ship?.quantum;
    if (!frame || !q) {
      qtMeter.reset();
      return null;
    }
    return qtMeter.push({ t_ms: frame.received_ms, seq: frame.seq, state: q.state, distance_m: q.distance_m, eta_s: q.eta_s, destination: q.destination, speed: ship?.speed ?? null });
  });
  const qtSpeedShown = $derived(qtSpeed ? qtSpeedText(qtSpeed.mps) : null);
  const gearText = $derived(ship?.gear ?? '—');
  const hull = $derived(ship?.hull ?? null);
  const shields = $derived(shieldView(ship));
  const shield = $derived(shields.level);
  const hydrogen = $derived(seen.hydrogen_fuel);
  const quantum = $derived(seen.quantum_fuel);
  const fuelText = (v: number | null) => (seen.blind ? 'unknown' : pct(v));
  const boost = $derived(ship?.boost ?? null);
  const faces = $derived(shields.faces);
  /** The screen passes it only when it wins over the hero and the live body (`awayShown`); menu and loading never over a ship. */
  const awayNow = $derived(away && (away.kind === 'closed' || !ship) ? away : null);
  /** Damage on Hull and Shields (lib/cockpit/damageFlash.ts): a fall of 3 points or more flashes
   *  the part lost; the hull going under 25 % blinks and stays critical until 30 %. Baselines
   *  (nothing flashes): the first frame, another ship or seat or recording, the first frame after
   *  a stale link, a seek. The trackers keep state and read the wall clock, so they are fed from
   *  an effect (before the DOM updates, so the frame and its flash paint together), not a derived. */
  const hullDmg = new DamageTracker(true);
  const shieldDmg = new DamageTracker();
  const dmgKey = $derived(`${ship?.class_name ?? ship?.name ?? ''}|${snap?.actor?.seat ?? ''}|${replay ? (telemetry.replay?.name ?? '') : ''}`);
  let dmg = $state.raw<{ hull: DamageView; shield: DamageView } | null>(null);
  $effect.pre(() => {
    if (!frame || !ship || hero || awayNow) {
      hullDmg.reset();
      shieldDmg.reset();
      dmg = null;
      return;
    }
    const r = replay ? telemetry.replay : null;
    const base = { seq: frame.seq, key: dmgKey, stale, at: Date.now(), replay: r ? { pos: r.position_ms, speed: r.speed } : null };
    dmg = { hull: hullDmg.push({ ...base, value: hull }), shield: shieldDmg.push({ ...base, value: shields.off ? null : shield }) };
  });
  const hullCrit = $derived(dmg?.hull.critical ?? false);
  const labels = $derived(faceLabels(faces.length));
  const powerOff = $derived(powerOffText(ship));
  const cm = $derived(ship?.countermeasures ?? null);
  /** The guns this seat reports, by name (guns.ts), equal ones as one; the display's strip has room for three lines and the count of the rest. */
  const guns = $derived(gunGroups(ship && Array.isArray(frame?.guns) ? frame.guns : [], layout === 'strip' ? 3 : 6));
  const chip = $derived(arenaChip(arena));
  /** The record of the current ship's 3D model (the frame's class, else the context's); null: unknown. */
  const modelWhat = $derived(shipModelWhat(ship?.class_name, context?.ship));

  // ---- Function adds (data already in the frame) ----
  const landed = $derived(sys.find((x) => x.id === 'landed')?.on ?? null);
  const gearMoving = $derived(ship?.gear === 'DEPLOYING' || ship?.gear === 'RETRACTING');
  /** Beside the speed: on the ground, or the gear down (or on its way) in flight. */
  const groundPill = $derived(
    landed === true
      ? { text: 'LANDED', cls: 'border-success/50 text-success' }
      : ship?.gear === 'DEPLOYED'
        ? { text: 'GEAR DOWN', cls: 'border-warning/60 bg-warning/10 text-warning' }
        : gearMoving
          ? { text: 'GEAR MOVING', cls: 'border-primary border-dashed text-foreground' }
          : null,
  );
  /** The G-load bar: |G| on 0..10 G, the session's peak as a tick. */
  const G_SCALE = 10;
  const gAbs = $derived(seen.g === null ? null : Math.min(G_SCALE, Math.abs(seen.g)));
  const gPeakAt = $derived(ship?.g_peak === null || ship?.g_peak === undefined ? null : Math.min(G_SCALE, Math.abs(ship.g_peak)));
  const offKeys = $derived(Array.isArray(ship?.power_off) ? ship.power_off : []);
  /** The heading tape (page layout): ticks every 5° within 45° either side, labels every 30°. */
  const tape = $derived.by(() => {
    const h = seen.heading;
    if (h === null || h === undefined || layout !== 'page') return null;
    const out: { at: number; major: boolean; text: string | null }[] = [];
    const first = Math.ceil((h - 45) / 5) * 5;
    for (let d = first; d <= h + 45; d += 5) {
      const n = ((d % 360) + 360) % 360;
      const text = n % 30 === 0 ? ({ 0: 'N', 90: 'E', 180: 'S', 270: 'W' } as Record<number, string>)[n] ?? String(n).padStart(3, '0') : null;
      out.push({ at: ((d - h + 45) / 90) * 100, major: n % 30 === 0, text });
    }
    return out;
  });

  // ---- Cockpit buttons ----
  const uid = $props.id();
  const cp = setCockpitPress(new CockpitPress(() => ({ on: buttons && !!frame && !!ship && !awayNow && !hero, replay, data: !!frame, stale, away: !!awayNow, touch: layout === 'strip' }), uid));
  const isNav = $derived(mode === 'NAVIGATION' || mode === 'NAV');
  const isScm = $derived(mode === 'SCM');
  // The window's control states, read only while the buttons draw (and not in a replay).
  // (Primitives: a new frame must not let go and take hold again, which would clear the states.)
  const buttonsOn = $derived(cp.on);
  const polling = $derived(buttonsOn && !replay);
  $effect(() => {
    if (!polling) return;
    return controls.hold();
  });
  // The cockpit speaks the answers (the quick bar's own sr-only line stays quiet meanwhile).
  $effect(() => {
    if (!buttonsOn) return;
    return controls.ownStatus();
  });
  $effect(() => {
    const s = controls.status;
    if (cp.on) cp.answer(s);
  });
  /** The window's one reason line: why no button presses, and where it is fixed when it can be. */
  const reasonLine = (r: string) =>
    r === 'Link stale'
      ? 'Link stale: no new data, the values are the last ones. Buttons off'
      : r === 'Game actions off' && controls.kind === 'local'
        ? 'Buttons off: choose "Metrics + actions" in Settings'
        : r === 'No data'
          ? 'Buttons off: no data from the game yet'
          : r === 'Replay'
            ? 'Buttons off: a replay is playing, nothing is sent to the game'
            : r === 'Away'
              ? 'Buttons off: not in the game world (menu or loading)'
              : `Buttons off: ${r.charAt(0).toLowerCase()}${r.slice(1)}`;
  const headLine = $derived(cp.on && cp.reason ? reasonLine(cp.reason) : stale && frame ? 'Link stale: no new data, the values are the last ones' : null);
  const gsafe = $derived(cp.on ? cp.view('gsafe').choice : null);
  /** On foot with the buttons on: the on-foot controls beside the vitals (FootPad). */
  const footButtons = $derived(buttons && !replay && !!frame && !ship && !awayNow && !hero);
  const modeButtons = $derived(cp.shows('mode_nav') || cp.shows('mode_scm'));
  /** A readout's value row beside a button: as high as the button (44 px on touch). */
  const valH = $derived(cp.on ? (cp.touch ? 'min-h-11' : 'min-h-8') : '');
</script>

{#snippet small(label: string, value: number | null, low: number, hue: string, quiet: boolean = false)}
  {@const lowNow = !quiet && isLow(value, low)}
  <div class="grid min-w-0 gap-1">
    <div class="flex flex-wrap items-baseline justify-between gap-x-2 text-[11.5px]">
      <span class="text-muted-foreground">{label}</span>
      <span class={cn('mono text-[11.5px]', lowNow && 'text-destructive font-semibold')}>{pct(value)}{lowNow ? ' LOW' : ''}</span>
    </div>
    <div class={cn('bg-muted h-1.5 overflow-hidden rounded-full', lowNow && 'ring-destructive ring-1')} role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={value === null ? undefined : Math.round(value * 100)} aria-valuetext={lowNow ? `${pct(value)}, low` : pct(value)}>
      <div class={cn('meter-fill', hue)} style="transform: scaleX({barScale(value)})"></div>
    </div>
  </div>
{/snippet}

{#snippet readout(label: string, text: string, tall: boolean = false)}
  <div class="ck-cell min-w-0">
    <div class="ck-lab text-muted-foreground text-[11.5px]">{label}</div>
    <!-- Beside a button (`tall`): the value sits in a row as high as the button, centred on it. -->
    <div class={cn('ck-rv mono text-[16px] font-semibold break-words', tall && cn('flex items-center', valH))}>{text}</div>
  </div>
{/snippet}

{#snippet altReadout(tall: boolean)}
  <div class="ck-cell relative min-w-0" title={qf.hint ?? undefined}>
    <div class="ck-lab text-muted-foreground text-[11.5px]">Altitude</div>
    <div class={cn('ck-rv mono text-[16px] font-semibold break-words', tall && cn('flex items-center', valH))}>{altText}{#if qf.hint}<span class="sr-only">{' '}{qf.hint}</span>{/if}</div>
    {#if qf.cell}
      <div class={cn('ck-qt text-[11px] leading-tight font-medium break-words', qfTone[qf.cell.tone])} title={qf.cell.title}>{qf.cell.text}<span class="sr-only">{' '}{qf.cell.title}</span></div>
    {/if}
  </div>
{/snippet}

{#snippet gReadout()}
  <div class="ck-cell min-w-0">
    <div class="ck-lab text-muted-foreground text-[11.5px]">G</div>
    <div class="ck-rv mono text-[16px] font-semibold break-words">{gText}</div>
    {#if gAbs !== null}
      <div class="bg-muted relative mt-1 h-1.5 rounded-full" role="meter" aria-label="G-load" aria-valuemin={0} aria-valuemax={G_SCALE} aria-valuenow={Math.round(gAbs * 10) / 10} aria-valuetext="{gText} G{gPeakAt !== null ? `, peak ${gPeakText}` : ''}">
        <div class="h-full overflow-hidden rounded-full"><div class={cn('meter-fill', gAbs > 6 ? 'bg-warning' : 'bg-primary')} style="transform: scaleX({barScale(gAbs / G_SCALE)})"></div></div>
        {#if gPeakAt !== null}<div class="bg-foreground absolute -top-0.5 -bottom-0.5 w-0.5 rounded-full" style="left: calc({(gPeakAt / G_SCALE) * 100}% - 1px)" title="Peak {gPeakText} G"></div>{/if}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet peakReadout()}
  {#if cp.shows('gpeak')}
    <!-- The label over a row as high as the button: the value and Reset side by side, centred. -->
    <div class="ck-cell min-w-0">
      <div class="ck-lab text-muted-foreground text-[11.5px]">Peak G</div>
      <div class={cn('flex min-w-0 items-center justify-between gap-2', valH)}>
        <span class="ck-rv mono text-[16px] font-semibold whitespace-nowrap">{gPeakText}</span>
        <CockpitButton control="gpeak" look="inline" label="Reset peak G" class="shrink-0">
          {#snippet face(badge)}<span>Reset</span><span class="sr-only"> peak G</span>{@render badge()}{/snippet}
        </CockpitButton>
      </div>
    </div>
  {:else}
    {@render readout('Peak G', gPeakText)}
  {/if}
{/snippet}

{#snippet modeReadout()}
  {#if cp.shows('mode_nav') || cp.shows('mode_scm')}
    <div class="ck-cell min-w-0">
      <div class="ck-lab text-muted-foreground text-[11.5px]" id="{uid}-mode">Mode</div>
      <div class="grid grid-cols-2 gap-2" role="group" aria-labelledby="{uid}-mode">
        <CockpitButton control="mode_nav" look="segment" label="NAV" pressed={isNav}>{#snippet face(badge)}<span>NAV</span>{@render badge()}{/snippet}</CockpitButton>
        <CockpitButton control="mode_scm" look="segment" label="SCM" pressed={isScm}>{#snippet face(badge)}<span>SCM</span>{@render badge()}{/snippet}</CockpitButton>
      </div>
    </div>
  {:else}
    {@render readout('Mode', mode ?? '—')}
  {/if}
{/snippet}

{#snippet gearReadout()}
  {#if cp.shows('gear')}
    <CockpitButton control="gear" look="cell" label="Gear" short="Gear" pressed={null} badge={false}>
      {#snippet face(badge)}
        <span class="flex items-center justify-between gap-1.5"><span class="text-muted-foreground text-[11.5px] font-semibold tracking-wider uppercase">Gear</span>{@render badge()}</span>
        <span class="ck-cell-v mono flex min-h-5 items-center text-[15px] leading-tight font-semibold break-words">{gearText}</span>
      {/snippet}
    </CockpitButton>
  {:else}
    <div class="min-w-0" aria-busy={gearMoving || undefined}>
      <div class="text-muted-foreground text-[11.5px]">Gear</div>
      <div class={cn('ck-rv mono text-[16px] font-semibold break-words', gearMoving && 'decoration-primary underline decoration-dashed decoration-2 underline-offset-4')}>{gearText}</div>
    </div>
  {/if}
{/snippet}

{#snippet gsafeCell()}
  {#if gsafe && cp.shows('gsafe')}
    <!-- G-safe beside the G-load: a tap switches it on, a 0.6 s hold switches it off. -->
    <CockpitButton control="gsafe" look="cell" label="G-safe" short="G-safe">
      {#snippet face(badge)}
        <span class="flex items-center justify-between gap-1.5"><span class="text-muted-foreground text-[11.5px] font-semibold tracking-wider uppercase">G-safe</span>{@render badge()}</span>
        <!-- How to press it, only while it can be pressed (inert: the window's reason says why). -->
        <span class="ck-cell-v text-muted-foreground flex min-h-5 items-center text-[12px] leading-tight">{cp.view('gsafe').disabled ? '' : gsafe.claim === 'on' ? 'Hold to switch off' : 'Tap to switch on'}</span>
      {/snippet}
    </CockpitButton>
  {/if}
{/snippet}

<!-- Name and state, never "overheated" or "empty", which the game does not send. -->
{#snippet gunList()}
  {#if guns.groups.length}
    <ul aria-label="Guns" class="ck-guns flex flex-wrap items-baseline gap-x-4 gap-y-1 text-[12px]">
      {#each guns.groups as g (`${g.name} ${g.state}`)}
        {const st = $derived(gunWord(g.state))}
        <li class="inline-flex min-w-0 max-w-full items-baseline gap-1.5">
          {#if g.n > 1}<span class="mono shrink-0">{g.n}×</span>{/if}
          <span class="min-w-0 [overflow-wrap:anywhere]">{g.name}</span>
          <span class={cn('mono shrink-0 text-[11.5px]', st.tone === 'warn' ? 'text-warning' : st.tone ? 'text-muted-foreground' : 'text-success')}>{st.word}</span>
        </li>
      {/each}
      {#if guns.more}<li class="text-muted-foreground">+{guns.more} more</li>{/if}
    </ul>
  {/if}
{/snippet}

{#snippet whereLine()}
  {#if placeLine}
    <span class="text-muted-foreground text-[12px] break-words"><span class="@max-[860px]/tele:hidden">{placeLine.full}</span><span class="@min-[860px]/tele:hidden">{placeLine.short}</span></span>
  {:else if where}
    <span class="text-muted-foreground text-[12px] break-words">{where}</span>
  {/if}
  {#if armistice}<span class="border-info/40 text-info rounded-md border px-1.5 py-px text-[11.5px]">Armistice zone</span>{/if}
  {#if crime !== null && crime >= 1}<span class="border-warning/50 bg-warning/10 text-warning rounded-md border px-1.5 py-px text-[11.5px] font-semibold">CrimeStat {crime}</span>{/if}
{/snippet}

{#snippet arenaLine()}
  {#if chip}
    <p class="border-info/40 bg-info/5 flex flex-wrap items-baseline gap-x-3 gap-y-0.5 rounded-md border px-2.5 py-1 text-[12.5px]">
      <span class="text-info font-medium break-words">{chip.text}</span>
      <span class="text-muted-foreground">This match: {chip.counts}</span>
    </p>
  {/if}
{/snippet}

{#snippet injuryLine()}
  <!-- From Game.log's HUD notices: each part with its tier and severity word, so colour is not the only cue. -->
  <div class="ck-injuries grid gap-0.5 text-[11.5px]">
    <p class="sr-only">{injuriesSpoken(injuryList, injuryNow)}</p>
    <p class="flex flex-wrap items-baseline gap-x-2 gap-y-0.5" aria-hidden="true">
      <span class="text-muted-foreground">Injuries</span>
      {#each injuryList as i, n (`${i.part}:${i.part_text}`)}
        {@const tone = injuryTone(i.severity)}
        {#if n > 0}<span class="text-muted-foreground">·</span>{/if}
        <span class={cn('mono', tone === 'danger' && 'text-destructive font-semibold', tone === 'warn' && 'text-warning')}>{injuryShort(i)} <span class="text-[10.5px] uppercase">{injuryWord(i)}</span></span>
      {/each}
    </p>
    {#if injuryAge}<p class="text-muted-foreground text-[11px]" aria-hidden="true">Last reported {injuryAge}, from Game.log</p>{/if}
  </div>
{/snippet}

{#snippet vitalsRow()}
  <div class="ck-vitals flex flex-wrap gap-x-5 gap-y-1 text-[12px]">
    <span><span class="text-muted-foreground">Heart rate</span> <span class="mono">{heartText}</span></span>
    <span><span class="text-muted-foreground">Body temp</span> <span class="mono">{tempText}</span></span>
    <span><span class="text-muted-foreground">Gravity</span> <span class="mono">{gravityText}</span></span>
  </div>
{/snippet}

<section aria-label="Cockpit" class={cn('maker-frame maker-card bg-card text-card-foreground rounded-xl border', layout === 'strip' && 'ck-strip', stale && frame && 'ck-stale', className)} data-maker-pos="center" data-stale={(stale && !!frame) || undefined}>
  {#if cp.on}<p class="sr-only" role="status" aria-live="polite">{cp.status}</p>{/if}
  {#if awayNow}
    <!-- Away: the game closed, at the main menu or loading. -->
    <AwayCard kind={awayNow.kind} block={awayNow.block} {onstats} />
  {:else if hero}
    <!-- Standby: no frame yet. -->
    <div class="ck-standby tactical-grid grid min-h-[200px] items-center gap-5 rounded-[inherit] px-5 py-5 @min-[860px]/tele:grid-cols-[3fr_2fr]" role="status" aria-live="polite">
      <div class="grid content-center justify-items-start gap-2">
        {#if HeroIcon}<HeroIcon class={cn('size-7', heroTone[hero.tone], hero.tone === 'info' && 'motion-safe:animate-spin')} aria-hidden="true" />{/if}
        <!-- The standby's state changing (waiting, stopped, starting…): the new words rise in. -->
        {#key hero.title}<h2 class="max-w-[40ch] text-[22px] leading-tight font-semibold" in:rise>{hero.title}</h2>{/key}
        {#if hero.detail}<p class="text-muted-foreground max-w-prose text-[13px]">{hero.detail}</p>{/if}
        {#if diagram}<LinkDiagram view={diagram} class="my-1" />{/if}
        {#if hero.action === 'start'}
          <Button class="mt-1" onclick={onstart} disabled={!canStart || starting}>
            <Play aria-hidden="true" />{starting ? 'Starting…' : 'Start'}
          </Button>
        {:else if hero.action === 'settings' && onsettings}
          <Button class="mt-1" onclick={onsettings}><Settings aria-hidden="true" />Open Settings</Button>
        {/if}
        {#if dialNotes}<DialNotes />{/if}
      </div>
      {#if steps.length}
        <ol aria-label="Setup steps" class="grid gap-2">
          {#each steps as step (step.id)}
            {@const Icon = stepIcon[step.state]}
            <li class={cn('bg-card/70 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 rounded-md border px-3 py-2', step.state === 'problem' && 'border-warning/50')} aria-current={step.state === 'now' ? 'step' : undefined}>
              <Icon class={cn('size-4 shrink-0', stepTone[step.state])} aria-hidden="true" />
              <span class={cn('text-[13px]', step.state === 'todo' ? 'text-muted-foreground' : 'font-medium')}>{step.label}</span>
              <span class={cn('mono ml-auto', stepTone[step.state])}>{step.text}</span>
            </li>
          {/each}
        </ol>
      {/if}
    </div>
  {:else if frame && !ship}
    <!-- On foot. -->
    <div class="grid gap-3 p-4">
      {@render arenaLine()}
      <WarningBand items={warn} />
      <div class="ck-foot grid gap-3 @min-[860px]/tele:grid-cols-[2.2fr_1fr]">
        <div class="ck-foot-pilot grid content-start gap-3" aria-label="Pilot" role="group">
          <div class="ck-foot-vitals grid grid-cols-1 gap-3 @min-[300px]/tele:grid-cols-2">
            <BigGauge label="Health" value={healthValue} text={healthText} low={0.3} size="xl" hue="em4" pos="left" />
            <BigGauge label="Oxygen" value={oxygen} text={oxygenText} low={0.2} size="xl" hue="em4" pos="center" />
          </div>
          <div class="ck-foot-readouts grid grid-cols-1 gap-3 @min-[520px]/tele:grid-cols-3">
            {@render readout('Heart rate', heartText)}
            {@render readout('Body temp', tempText)}
            {@render readout('Gravity', gravityText)}
          </div>
          {#if footButtons}<FootPad class="ck-foot-pad" />{/if}
        </div>
        <div class="maker-frame bg-muted/40 grid content-start gap-2 rounded-lg border px-3 py-2.5" data-maker-pos="right">
          <p class="text-muted-foreground max-w-prose text-[13px]">Not in a vehicle.</p>
          {#if placeLine || where || armistice || (crime !== null && crime >= 1)}<p class="flex flex-wrap items-baseline gap-x-2 gap-y-1 text-[12px] break-words"><span class="text-muted-foreground">Where:</span> {@render whereLine()}</p>{/if}
          {#if hunger !== null}{@render small('Food', hunger, 0.25, 'bg-em4')}{/if}
          {#if thirst !== null}{@render small('Drink', thirst, 0.25, 'bg-em4')}{/if}
          {#if injuryList.length}{@render injuryLine()}{/if}
        </div>
      </div>
    </div>
  {:else if frame && ship}
    <!-- In a ship. -->
    <div class="ck-body grid gap-3 p-4">
      <div class="ck-head grid gap-3">
        <div class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
          <h2 class="text-[16px] font-semibold break-words">{shipName ?? 'Ship'}</h2>
          {#if internal && className_ && className_ !== shipName}<span class="mono text-muted-foreground text-[12px] break-all">{className_}</span>{/if}
          {#if seat.seat}<span class="text-[12.5px] font-medium">{seat.seat}</span>{/if}
          {#if seat.vehicle || seat.since}<span class="text-muted-foreground text-[12px]">{[seat.vehicle, seat.since].filter(Boolean).join(', ')}</span>{/if}
          {@render whereLine()}
        </div>
        {@render arenaLine()}
        <WarningBand items={warn} noLamps={layout === 'strip' && Array.isArray(ship.lamps) && ship.lamps.length > 0} />
        {#if headLine || (cp.on && Array.isArray(ship.lamps) && ship.lamps.length)}
          <div class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5">
            {#if cp.on && Array.isArray(ship.lamps) && ship.lamps.length}<span class="text-muted-foreground text-[11.5px] font-semibold tracking-wider uppercase">Cockpit lights</span>{/if}
            {#if headLine}<span id={cp.reasonId} class="ck-why text-foreground inline-flex items-center gap-1.5 text-[13px] font-semibold">{#if cp.on && cp.reason}<Ban class="text-warning size-[1.05em] shrink-0" aria-hidden="true" />{:else}<TriangleAlert class="text-warning size-[1.05em] shrink-0" aria-hidden="true" />{/if}<span>{headLine}{#if cp.reason === 'Game actions off' && controls.kind === 'local'}<span class="sr-only"> &gt; Live telemetry</span>{/if}</span></span>{/if}
          </div>
        {/if}
        <LampStrip lamps={ship.lamps ?? null} wide={layout === 'page'} />
        <QuantumStrip quantum={ship.quantum ?? null} low={qf.low} />
        <!-- On the strip under the lights, the column with room to spare. -->
        {#if layout === 'strip'}{@render gunList()}{/if}
      </div>
      <div class="ck-ship grid gap-4 @min-[520px]/tele:grid-cols-2 @min-[860px]/tele:grid-cols-[minmax(min-content,1fr)_2.2fr_minmax(min-content,1fr)]">
        <div class="ck-flight maker-frame maker-pad grid min-w-0 content-start gap-3 rounded-lg @min-[520px]/tele:min-w-[224px]" role="group" aria-label="Flight" data-maker-pos="left">
          <div>
            <div class="text-muted-foreground text-[12px]">Speed</div>
            <div class="flex flex-wrap items-baseline gap-1.5">
              {#if qtSpeedShown && qtSpeed}
                <span class="ck-speed mono text-[44px] leading-none font-semibold break-words">{qtSpeedShown.value}</span>
                <span class="text-muted-foreground text-[12px]">{qtSpeedShown.unit}{#if qtSpeed.est}{' '}<span title="Estimated from the remaining distance of the jump">est.</span>{/if}</span>
              {:else}
                <span class="ck-speed mono text-[44px] leading-none font-semibold break-words">{speedText}</span>
                <span class="text-muted-foreground text-[12px]">m/s</span>
              {/if}
              {#if groundPill}<span class={cn('mono ml-auto self-center rounded-md border px-1.5 py-0.5 text-[11.5px] font-semibold tracking-wider', groundPill.cls)} aria-busy={groundPill.text === 'GEAR MOVING' || undefined}>{groundPill.text}</span>{/if}
            </div>
          </div>
          <div class={cn('ck-readouts grid grid-cols-2 gap-x-4 gap-y-2', cp.on && 'ck-readouts-btn')}>
            {@render readout('Vertical', vsiText)}
            {@render gReadout()}
            {@render peakReadout()}
            {@render readout('Heading', headingText_, cp.shows('gpeak'))}
            {#if altText !== null}{@render altReadout(modeButtons)}{:else if modeButtons}<div aria-hidden="true"></div>{/if}
            {@render modeReadout()}
            {@render gearReadout()}
            {@render gsafeCell()}
          </div>
          {#if tape}
            <div class="ck-tape border-border relative h-7 overflow-hidden rounded-md border" role="img" aria-label="Heading {headingText_}">
              {#each tape as t (t.at)}
                <span class={cn('bg-muted-foreground absolute bottom-0 w-px', t.major ? 'h-2.5' : 'h-1.5')} style="left: {t.at}%"></span>
                {#if t.text}<span class="mono text-muted-foreground absolute top-0.5 -translate-x-1/2 text-[11.5px] leading-none" style="left: {t.at}%">{t.text}</span>{/if}
              {/each}
              <span class="bg-primary absolute inset-y-0 left-1/2 w-0.5 -translate-x-1/2" aria-hidden="true"></span>
            </div>
          {/if}
          {#if seen.blind}<p class="text-muted-foreground max-w-prose text-[11.5px]">This seat does not get the pilot's instruments: fuel is unknown here, and so are speed, heading, vertical and G while they read 0.</p>{/if}
        </div>

        <div class="ck-shipgrp grid content-start gap-3 @min-[520px]/tele:order-last @min-[520px]/tele:col-span-2 @min-[860px]/tele:order-none @min-[860px]/tele:col-span-1" role="group" aria-label="Ship">
          <div class="ck-gauges grid grid-cols-1 gap-3 @min-[520px]/tele:grid-cols-2">
            <BigGauge label="Hull" value={hull} text={pct(hull)} low={0.3} hue="accent-2" loss={dmg?.hull.loss ?? null} lossN={dmg?.hull.n ?? 0} flicker={dmg?.hull.flicker ?? 0} critical={hullCrit} />
            <BigGauge label="Shields" value={shield} text={shields.off ? 'Off' : pct(shield)} low={0.1} hue="primary" control="shields" loss={dmg?.shield.loss ?? null} lossN={dmg?.shield.n ?? 0} />
            <BigGauge label="Hydrogen" value={hydrogen} text={fuelText(hydrogen)} low={0.15} hue="success" />
            <BigGauge label="Quantum" value={quantum} text={fuelText(quantum)} low={0.15} hue="info" />
          </div>
          {@render small('Boost', boost, 0.1, 'bg-em4')}
          {#if faces.length}
            <div class="grid gap-1.5">
              <div class="grid gap-x-3 gap-y-1.5" style="grid-template-columns: repeat({Math.min(faces.length, 4)}, minmax(0, 1fr))" role="group" aria-label="Shield faces">
                {#each faces as v, i (i)}
                  {@render small(labels[i] ?? `F${i + 1}`, v, 0.1, 'bg-primary', !shields.faceLow[i])}
                {/each}
              </div>
              <p class="text-muted-foreground max-w-prose text-[11.5px]">{#if faces.length !== 1 && faces.length !== 4}Which side each face covers is not known for this ship: F1, F2… as the game lists them. {/if}At full charge a face shows its share of the tuning.</p>
            </div>
          {/if}
          {#if layout !== 'strip'}{@render gunList()}{/if}
        </div>

        <div class="ck-pilot grid min-w-0 content-start gap-3 @min-[520px]/tele:min-w-[200px]" role="group" aria-label="Pilot">
          <BigGauge label="Health" value={healthValue} text={healthText} low={0.3} hue="em4" pos="right" />
          <BigGauge label="Oxygen" value={oxygen} text={oxygenText} low={0.2} hue="em4" pos="right" />
          {#if hunger !== null || thirst !== null}
            <div class="grid grid-cols-2 gap-x-3">
              {@render small('Food', hunger, 0.25, 'bg-em4')}
              {@render small('Drink', thirst, 0.25, 'bg-em4')}
            </div>
          {/if}
          {@render vitalsRow()}
        </div>
      </div>
      {#if sys.length || powerOff !== null}
        <div class="ck-sys grid gap-3">
          {#if sys.length}
            <ul aria-label="Systems" class={cn('flex flex-wrap items-center', cp.on ? 'gap-2' : 'gap-1.5')}>
              {#each sys.filter((x) => !(cp.on && layout === 'strip' && ((x.id === 'landed' && landed !== null) || (x.id === 'gear' && cp.shows('gear'))))) as s (s.id)}
                {@const ctl = s.id === 'lights' ? 'lights' : s.id === 'gear' ? 'gear' : null}
                {@const word = s.text ?? (s.on === null ? '—' : s.on ? 'ON' : 'OFF')}
                {@const wordCls = cn('mono text-[11.5px]', s.on === true ? 'text-success' : s.on === false ? 'text-muted-foreground' : 'text-muted-foreground/60')}
                {#if ctl && cp.shows(ctl)}
                  <li class="inline-flex">
                    <CockpitButton control={ctl} look="pill" label={s.label} short={s.label} badge={false}>
                      {#snippet face(badge)}<span>{s.label}</span><span class={wordCls}>{word}</span>{@render badge()}{/snippet}
                    </CockpitButton>
                  </li>
                {:else}
                  {@const moving = s.id === 'gear' && (s.text === 'DEPLOYING' || s.text === 'RETRACTING')}
                  <li class={cn('inline-flex items-center gap-2 rounded-full border px-2.5 py-0.5 text-[12px]', moving && 'border-primary border-dashed')} aria-busy={moving || undefined}>
                    <span>{s.label}</span>
                    <span class={wordCls}>{word}</span>
                  </li>
                {/if}
              {/each}
              {#if cm?.decoy !== null && cm?.decoy !== undefined}
                <li class="inline-flex items-center gap-2 rounded-full border px-2.5 py-0.5 text-[12px]"><span>Decoys</span><span class="mono text-[11.5px]">{cm.decoy}</span></li>
              {/if}
              {#if cm?.noise !== null && cm?.noise !== undefined}
                <li class="inline-flex items-center gap-2 rounded-full border px-2.5 py-0.5 text-[12px]"><span>Noise</span><span class="mono text-[11.5px]">{cm.noise}</span></li>
              {/if}
            </ul>
          {/if}
          {#if powerOff !== null}
            <div class="grid gap-1 text-[12px] break-words">
              <div class="flex flex-wrap items-center gap-1.5" role="group" aria-label="Off">
                <span class="text-muted-foreground">Off:</span>
                {#if !offKeys.length}
                  <span>{powerOff}</span>
                {:else}
                  {#each offKeys as k (k)}
                    {#if k === 'weapons' && cp.shows('weapons')}
                      <CockpitButton control="weapons" look="pill" label="Weapons" short="Weapons" badge={false}>
                        {#snippet face(badge)}<span class="font-medium">{POWER_LABEL[k]}</span><span class="text-muted-foreground mono text-[11.5px] tracking-wide uppercase">Turn on</span>{@render badge()}{/snippet}
                      </CockpitButton>
                    {:else}
                      <span class="border-border rounded-full border px-2 py-0.5 font-medium">{POWER_LABEL[k] ?? humanName(k)}</span>
                    {/if}
                  {/each}
                {/if}
              </div>
              <span class="text-muted-foreground block text-[11.5px]">The game reports these as off. A ship without the part reads off too.</span>
            </div>
          {/if}
        </div>
      {/if}
      {#if layout === 'page'}<ShipModelCard what={modelWhat} name={shipName} />{/if}
    </div>
  {:else}
    <!-- No frame and no hero (the screen always passes one of them); kept so the block never collapses. -->
    <div class="tactical-grid text-muted-foreground grid min-h-[200px] place-items-center rounded-[inherit] p-5 text-[13px]">No frame yet.</div>
  {/if}
</section>

<style>
  /*
   * Orientation and very wide pages, on top of the Tailwind classes above (component styles are
   * not in a cascade layer, so they win over the utilities). Only grid shape and type size
   * change; the order of the values stays the markup's.
   */

  /* Tall page (portrait window, under 860px): one column, large numbers, a taller standby block. */
  @media (orientation: portrait) {
    @container tele (max-width: 859.98px) {
      .ck-standby {
        min-height: clamp(200px, 40vh, 560px);
        align-content: center;
      }
      .ck-ship {
        grid-template-columns: minmax(0, 1fr);
      }
      .ck-shipgrp {
        order: 0;
        grid-column: auto;
      }
      .ck-speed {
        font-size: clamp(44px, 14cqi, 88px);
      }
      .ck-rv {
        font-size: 20px;
      }
    }
    @container tele (min-width: 520px) and (max-width: 859.98px) {
      .ck-readouts {
        grid-template-columns: repeat(4, minmax(0, 1fr));
      }
      .ck-pilot {
        grid-template-columns: repeat(2, minmax(0, 1fr));
      }
      .ck-vitals {
        grid-column: 1 / -1;
      }
    }
  }

  /*
   * The telemetry display's strip (wide and short), from 1200 px wide (a 1280x360 panel too): four columns in a ship. `.ck-ship` gives its
   * three groups to the body's grid; the status block and the systems take the first and last
   * column. The gauges stay 2x2 and a little smaller, so the block fits 480 CSS px of height.
   */
  @container tele (min-width: 1200px) {
    .ck-strip .ck-body {
      grid-template-columns: minmax(0, 1.25fr) minmax(13rem, 0.7fr) minmax(0, 1.45fr) minmax(0, 1.15fr);
      grid-template-rows: auto 1fr;
      column-gap: 1.25rem;
      align-items: start;
    }
    .ck-strip .ck-head {
      grid-column: 1;
      grid-row: 1 / span 2;
    }
    .ck-strip .ck-ship {
      display: contents;
    }
    .ck-strip .ck-flight {
      grid-column: 2;
      grid-row: 1 / span 2;
    }
    .ck-strip .ck-shipgrp {
      grid-column: 3;
      grid-row: 1 / span 2;
    }
    .ck-strip .ck-gauges {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .ck-strip .ck-pilot {
      grid-column: 4;
      grid-row: 1;
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .ck-strip .ck-pilot > :nth-child(n + 3) {
      grid-column: 1 / -1;
    }
    .ck-strip .ck-sys {
      grid-column: 4;
      grid-row: 2;
    }
    .ck-strip :global(.gauge-value) {
      font-size: clamp(24px, 5vh, 44px);
    }
    /* Read at arm's length: the strip's type grows with the window's height (the display's own
       zoom keeps it near 480 CSS px, so there the sizes are as before; a tall browser window on a
       tablet or a second monitor gets larger figures), and the card fills the page's height. */
    .ck-strip .ck-speed {
      font-size: clamp(44px, 9.2vh, 80px);
    }
    .ck-strip .ck-rv {
      font-size: clamp(16px, 3.4vh, 26px);
    }
    .ck-strip .ck-lab,
    .ck-strip :global(.gauge-label) {
      font-size: clamp(11.5px, 2.4vh, 16px);
    }
  }
  :global(.td-page) > .ck-strip:first-child {
    min-height: 100%;
  }

  /*
   * Flight readouts with buttons: one grid, each pair in a row shares its top and height. Every
   * cell is its label over its value; a label is one line of the same size, so the pair's labels
   * share a baseline; a value beside a button sits in a row as high as the button. The Gear and
   * G-safe cells (buttons with their label inside) stretch to one height.
   */
  .ck-readouts-btn {
    align-items: stretch;
  }
  .ck-readouts-btn .ck-cell {
    display: grid;
    grid-template-rows: auto 1fr;
    align-content: start;
  }
  .ck-readouts-btn .ck-lab {
    line-height: 16px;
    white-space: nowrap;
  }

  /* A stale link: the figures and lamps go quiet, so old values never read as live. By colour,
     never by opacity: every word keeps 4.5:1 (muted on the card); lenses lose their tint and lit
     edge; only the bars and the hatch fade. */
  .ck-stale :global(:is(.mono, .gauge-value)) {
    color: var(--muted-foreground);
  }
  .ck-stale :global(.lens),
  .ck-stale :global(.lens span) {
    color: var(--muted-foreground);
  }
  .ck-stale :global(.lens) {
    background: transparent;
    border-color: var(--border);
  }
  /* Status words and chips too (ON, OK, LANDED, a warning's tint): an old state never reads as a
     live green or red. The "Link stale" line itself keeps its mark: it says so in words. */
  .ck-stale :global(:is(.text-success, .text-warning, .text-destructive, .text-info):not(.ck-why, .ck-why *)) {
    color: var(--muted-foreground);
  }
  .ck-stale :global(:is(li, [role='status'] > span, [role='status'] > span > span)) {
    border-color: var(--border);
    background-color: transparent;
  }
  .ck-stale :global(:is([role='meter'], .lamp-hatch)) {
    opacity: 0.55;
    filter: grayscale(1);
  }

  /* A short window (a 1280x360 panel, a phone lying down): the on-foot controls first, above the
     vitals, so they are on screen without scrolling; the vitals cards shorter. */
  @media (max-height: 520px) {
    .ck-foot-pilot :global(.ck-foot-pad) {
      order: -1;
    }
    .ck-foot-vitals :global(.maker-frame) {
      padding-block: 0.375rem;
    }
  }

  /* Very wide page: wider flight and pilot columns, the four ship gauges in one row. */
  @container tele (min-width: 1500px) {
    .ck-ship {
      grid-template-columns: minmax(16rem, 1fr) minmax(0, 2fr) minmax(16rem, 1fr);
      column-gap: 1.5rem;
    }
    .ck-gauges {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
    .ck-foot {
      grid-template-columns: minmax(0, 3fr) minmax(16rem, 1fr);
    }
    .ck-foot-pilot {
      grid-template-columns: minmax(0, 2fr) minmax(12rem, 1fr);
      align-items: start;
    }
    .ck-foot-readouts {
      grid-template-columns: minmax(0, 1fr);
    }
    /* The on-foot controls under the vitals, across the whole pilot block: six lenses in a row. */
    .ck-foot-pilot :global(.ck-foot-pad) {
      grid-column: 1 / -1;
    }
    .ck-foot-pilot :global(.ck-foot-pad .foot-lenses) {
      grid-template-columns: repeat(6, minmax(0, 1fr));
    }
    /* The strip has the height: bigger lenses and names. */
    .ck-strip .ck-foot-pilot :global(.ck-foot-pad .ab-btn) {
      min-height: 3.5rem;
      font-size: 16px;
    }
  }
</style>
