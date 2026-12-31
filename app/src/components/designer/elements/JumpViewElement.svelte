<script lang="ts">
  /**
   * `jump_view`: a quantum trip as a picture (lib/designer/jumpView.ts works out the phase, the
   * shapes, the tunnel and the engage; this only draws). One SVG on a 100 by 100 grid, strokes in
   * the look's colours (jumpView.css), the words under it or beside it.
   *
   * SVG, not a canvas: the look's colours reach it as CSS variables with no reading of styles, its
   * still picture is sharp at any size, and a frame changes a few attributes (a dash, a transform,
   * an opacity) of about thirty shapes. It moves only while the drive calibrates or travels, at most
   * 30 frames a second, and stops while it is off screen, while the window is hidden, and for good
   * where `still` (over the game, on a stream, a look without motion, reduced motion, performance
   * mode): there the same phase is drawn as a still picture with the same words.
   */
  import { untrack } from 'svelte';
  import type { JumpViewEl } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import type { Look } from '@/lib/designer/look';
  import { DESTINATIONS, ENGAGE_MS, FRAME_MS, JumpClock, JumpSpeed, PORTALS, destinationOf, engageFrame, follow, hotRun, jumpNote, jumpSpeedText, jumpWords, moves, pathOf, phaseOf, pointAt, portalOf, scanLines, shares, spokenJump, streaksOf, tunnelRings, type DestinationKind } from '@/lib/designer/jumpView';
  import { MIN_WORD_PX, textWidth } from '@/lib/designer/fit';
  import MissingFace from './MissingFace.svelte';

  let { el, values, look, now = 0, still = false, labelPx = 14, valuePx = 18, wide = 1 }: { el: JumpViewEl; values: TelemetrySignals | null; look: Look; now?: number; still?: boolean; labelPx?: number; valuePx?: number; wide?: number } = $props();

  let w = $state(0);
  let h = $state(0);
  const phase = $derived(phaseOf(values));
  const portal = $derived(portalOf(el.style, look));
  const shape = $derived(PORTALS[portal]);
  /** The shape's paths, once per shape: each run of the outline on its own (each is traced in turn). */
  const d = $derived({
    runs: shape.line.map((r) => pathOf([r])),
    line: pathOf(shape.line),
    heavy: pathOf(shape.heavy),
    fine: pathOf(shape.fine),
    alt: shape.alt ? pathOf(shape.alt) : '',
    scan: shape.tunnel.pixel ? pathOf(scanLines(shape)) : '',
  });
  /** Where the jump ends. The drive may drop its destination as it arrives, so the cooldown keeps the last one. */
  let lastPlace = $state<DestinationKind>('marker');
  $effect(() => {
    const now = destinationOf(values);
    if (phase.t === 'traveling') lastPlace = now ?? 'marker';
  });
  const place = $derived(phase.t === 'cooldown' ? lastPlace : (destinationOf(values) ?? 'marker'));
  const dest = $derived({ mark: pathOf(DESTINATIONS[place].mark), fine: pathOf(DESTINATIONS[place].fine), dot: DESTINATIONS[place].dot });
  const meter = new JumpSpeed();
  // The clock too: a distance that no longer falls has no speed.
  const speed = $derived(jumpSpeedText((void now, meter.push(values))));
  const said = $derived([spokenJump(phase), speed.replace('est.', 'estimated')].filter(Boolean).join(', '));

  // ---- Room: the picture, and the words under it or beside it.
  const side = $derived(w > h * 1.3);
  const fit = (len: number, room: number, want: number) => Math.round(Math.max(MIN_WORD_PX, Math.min(want, room / (textWidth(Math.max(1, len), 1) * wide))) * 10) / 10;
  /** The words' room as `box` gives it. */
  const words = $derived.by(() => {
    const all = jumpWords(phase);
    const room = side ? w - Math.min(h, w * 0.52) - Math.max(4, Math.min(w, h) * 0.04) : w;
    return { ...all, note: jumpNote(all.note === 'No arrival time from the game' && speed ? '' : all.note, speed, Math.floor(room / (textWidth(1, MIN_WORD_PX) * wide))) };
  });
  const box = $derived.by(() => {
    const gap = Math.max(4, Math.min(w, h) * 0.04);
    if (side) {
      const p = Math.min(h, w * 0.52);
      const room = w - p - gap;
      return { p, gap, head: fit(words.head.length, room, Math.min(valuePx * 1.1, h * 0.26)), note: fit(words.note.length, room, labelPx), label: fit((words.label ?? '').length, room, labelPx) };
    }
    const head = fit(words.head.length, w, Math.min(valuePx * 0.85, h * 0.13));
    const note = fit(words.note.length, w, labelPx);
    const label = words.label ? fit(words.label.length, w, labelPx * 0.95) : 0;
    const th = head * 1.15 + (label ? label * 1.25 : 0) + (words.note ? note * 1.35 : 0);
    return { p: Math.min(w, h - th - gap), gap, head, note, label };
  });
  const showPic = $derived(box.p >= 28);
  /** A line's width in the picture's units: about 1.2 px on screen when small, up to 2.6 px when large. */
  const jw = $derived(box.p > 0 ? (Math.max(1.2, Math.min(2.6, box.p / 110)) * 94) / box.p : 1);
  // ---- Time: only while the phase moves, on screen, in a visible window, with motion.
  let onScreen = $state(true);
  let pageShown = $state(typeof document === 'undefined' || document.visibilityState !== 'hidden');
  let pic = $state<SVGSVGElement | null>(null);
  $effect(() => {
    if (typeof document === 'undefined') return;
    const on = () => (pageShown = document.visibilityState !== 'hidden');
    document.addEventListener('visibilitychange', on);
    return () => document.removeEventListener('visibilitychange', on);
  });
  $effect(() => {
    if (!pic || typeof IntersectionObserver !== 'function') return;
    const io = new IntersectionObserver((es) => (onScreen = es.some((e) => e.isIntersecting)));
    io.observe(pic);
    return () => io.disconnect();
  });

  const clock = new JumpClock();
  let engagedAt = $state<number | null>(null);
  let flare = $state(0);
  $effect(() => {
    const ev = clock.note(phase.t);
    untrack(() => {
      if (ev === 'engage') engagedAt = still ? null : performance.now();
      else if (phase.t !== 'traveling') engagedAt = null;
      if (ev === 'ready' && !still) flare++;
    });
  });

  const target = $derived(phase.t === 'calibrating' ? phase.cal : phase.t === 'ready' || phase.t === 'cooldown' ? 1 : 0);
  const near = $derived(phase.t === 'traveling' ? phase.near : 0);
  const running = $derived(!still && showPic && onScreen && pageShown && moves(phase));
  let frame = $state(0);
  /** The outline as far as the trace has drawn it; opened mid-calibration it starts where the reading is. */
  let drawn = $state(untrack(() => target));
  /** Seconds of the tunnel run so far, slower as the arrival nears. */
  let travel = $state(0);
  $effect(() => {
    // Stopped (another phase, hidden, off screen): the trace stays with the reading, so it goes on
    // from there when the loop starts again instead of running back to where it stopped.
    if (!running) {
      const t = target;
      untrack(() => (drawn = t));
      return;
    }
    let id = 0;
    let last = 0;
    const tick = (ms: number) => {
      id = requestAnimationFrame(tick);
      if (last && ms - last < FRAME_MS - 2) return;
      const dt = last ? Math.min(ms - last, 100) : 0;
      last = ms;
      travel += (dt / 1000) * (1 - 0.75 * near);
      if (phase.t === 'calibrating') drawn = follow(drawn, target, dt);
      frame = ms;
    };
    id = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(id);
  });
  /** How much of the outline is drawn: following the calibration while it moves, else the reading itself. */
  const f = $derived(running && phase.t === 'calibrating' ? drawn : target);
  const eng = $derived(engagedAt !== null && running && frame - engagedAt < ENGAGE_MS ? engageFrame(Math.max(0, frame - engagedAt)) : null);
  const run = $derived(still ? 0 : travel);

  /** The faint track: as far as the spool went before the jump, whole otherwise. */
  const track = $derived(phase.t === 'spooling' || phase.t === 'calibrating' ? phase.spool : 1);
  const trackPart = $derived(shares(shape.line, track));
  const part = $derived(shares(shape.line, f));
  const hot = $derived(phase.t === 'calibrating' ? hotRun(shape.line, f) : null);
  const dot = $derived(phase.t === 'calibrating' ? pointAt(shape.line, f) : null);
  const pulse = $derived(running ? 0.5 + 0.5 * Math.sin((frame / 1200) * Math.PI * 2) : 0.5);
  const rings = $derived(phase.t === 'traveling' ? tunnelRings(shape, run) : []);
  const streaks = $derived(phase.t === 'traveling' ? streaksOf(shape, run) : []);
  const dash = (s: number) => (s >= 0.999 ? undefined : `${Math.round(s * 1000)} 2000`);

  const R = 34;
</script>

{#snippet destination()}
  <path class="cp-jump-mark" d={dest.mark} />
  <path class="cp-jump-fine" d={dest.fine} />
  {#if dest.dot}<circle class="cp-jump-spot" r={dest.dot} />{/if}
{/snippet}

{#if phase.t === 'missing'}
  <div class="cp-jump" data-phase="missing"><MissingFace r={phase.r} /></div>
{:else}
  <div class="cp-jump" data-phase={phase.t} data-near={near > 0 || undefined} data-side={side || undefined} bind:clientWidth={w} bind:clientHeight={h} style:gap="{box.gap}px" role="img" aria-label={said}>
    {#if showPic && phase.t !== 'off'}
      <svg bind:this={pic} class="cp-jump-pic" viewBox="-47 -47 94 94" width={box.p} height={box.p} data-portal={portal} data-weight={shape.weight} data-pixel={shape.tunnel.pixel || undefined} style:--jw="{Math.round(jw * 1000) / 1000}px" aria-hidden="true">
        {#if phase.t === 'traveling'}
          <g class="cp-jump-tunnel" opacity={(eng ? eng.tunnel : 1) * (1 - 0.6 * near)}>
            {#if d.scan}<path class="cp-jump-scan" d={d.scan} />{/if}
            {#each streaks as s, i (i)}<line class="cp-jump-streak" data-blunt={shape.tunnel.blunt || undefined} x1={s.x1} y1={s.y1} x2={s.x2} y2={s.y2} opacity={s.opacity} />{/each}
            {#each rings as r, i (i)}
              <g transform="rotate({r.turn}) scale({r.scale})" opacity={r.opacity} style:--jk={Math.round((Math.min(1.3, Math.max(0.5, r.scale)) / r.scale) * 1000) / 1000}>
                {#if r.alt}
                  <path class="cp-jump-line" d={d.alt} />
                {:else}
                  {#if shape.tunnel.claws}
                    {#each d.runs as run, k (k)}<path class="cp-jump-line" d={run} transform="translate({(k === 0 ? -1 : 1) * 7 * r.close} 0)" />{/each}
                  {:else}
                    <path class="cp-jump-line" d={d.line} />
                  {/if}
                  {#if d.heavy}<path class="cp-jump-heavy" d={d.heavy} />{/if}
                  {#if d.fine}<path class="cp-jump-fine" d={d.fine} />{/if}
                  {#each shape.dots as [x, y, rr] (`${x} ${y}`)}<circle class="cp-jump-spot" cx={x} cy={y} r={rr} />{/each}
                {/if}
              </g>
            {/each}
          </g>
          {#if near > 0}
            <g class="cp-jump-marker" data-place={place} transform="scale({0.3 + 0.9 * near})">
              {@render destination()}
            </g>
          {/if}
          {#if eng}
            {#if eng.rushOpacity > 0}
              <g transform="scale({eng.rush})" opacity={eng.rushOpacity}>
                <path class="cp-jump-line" d={d.line} />
                {#if d.heavy}<path class="cp-jump-heavy" d={d.heavy} />{/if}
              </g>
            {/if}
            {#if eng.dots !== null}
              <circle class="cp-jump-dot" cx={-R * (1 - eng.dots)} cy="0" r="2.4" />
              <circle class="cp-jump-dot" cx={R * (1 - eng.dots)} cy="0" r="2.4" />
            {/if}
            {#if eng.spark > 0}
              <g class="cp-jump-spark" opacity={eng.spark} transform="scale({1 + 2.5 * (1 - eng.spark)})">
                <circle r="3" /><path d="M0 -9V-5M0 5V9M-9 0H-5M5 0H9" />
              </g>
            {/if}
          {/if}
        {:else}
          <!-- Before the jump, ready, cooling down: the outline as far as it is drawn. -->
          <g class="cp-jump-still">
            {#if phase.t === 'idle' || phase.t === 'spooling' || phase.t === 'calibrating'}<path class="cp-jump-ghost" d={d.line} />{/if}
            {#if phase.t === 'ready'}<path class="cp-jump-glow" d={d.line} />{/if}
            {#each d.runs as run, k (k)}{#if (trackPart[k] ?? 0) > 0}<path class="cp-jump-track" d={run} pathLength="1000" stroke-dasharray={dash(trackPart[k]!)} />{/if}{/each}
            {#each d.runs as run, k (k)}{#if (part[k] ?? 0) > 0}<path class="cp-jump-line" d={run} pathLength="1000" stroke-dasharray={dash(part[k]!)} />{/if}{/each}
            {#if d.heavy && f > 0}<path class="cp-jump-heavy" d={d.heavy} pathLength="1000" stroke-dasharray={dash(f)} />{/if}
            {#if d.fine && f > 0}<path class="cp-jump-fine" d={d.fine} pathLength="1000" stroke-dasharray={dash(f)} />{/if}
            {#if f >= 0.999}{#each shape.dots as [x, y, rr] (`${x} ${y}`)}<circle class="cp-jump-spot" cx={x} cy={y} r={rr} />{/each}{/if}
            {#if hot}<path class="cp-jump-hot" d={d.runs[hot.run]} pathLength="1000" stroke-dasharray="{Math.round((hot.to - hot.from) * 1000)} 2000" stroke-dashoffset={-Math.round(hot.from * 1000)} />{/if}
            {#if dot}
              <circle class="cp-jump-halo" cx={dot[0]} cy={dot[1]} r={4.5 + 1.5 * pulse} />
              <circle class="cp-jump-dot" cx={dot[0]} cy={dot[1]} r="2.2" />
            {/if}
            {#if phase.t === 'cooldown'}
              <!-- As large as the arrival left it (`0.3 + 0.9 * near` at its end): it dims, it does not shrink. -->
              <g class="cp-jump-marker" data-place={place} transform="scale(1.2)">{@render destination()}</g>
            {/if}
          </g>
          {#key flare}
            {#if flare && phase.t === 'ready'}
              <g class="cp-jump-flare"><path class="cp-jump-line" d={d.line} />{#if d.heavy}<path class="cp-jump-heavy" d={d.heavy} />{/if}</g>
            {/if}
          {/key}
        {/if}
      </svg>
    {/if}
    <span class="cp-jump-words" aria-hidden="true">
      {#if words.label}<span class="cp-jump-label" style:font-size="{box.label}px">{words.label}</span>{/if}
      <b class="cp-jump-head" data-tone={words.tone} style:font-size="{box.head}px">{words.head}</b>
      {#if words.note}<span class="cp-jump-note" style:font-size="{box.note}px">{words.note}</span>{/if}
    </span>
  </div>
{/if}
