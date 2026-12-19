<script lang="ts">
  /**
   * The Live screen's cockpit (docs/user-guide.md#live-telemetry): one block that is there in
   * every state, so nothing below it remounts when the state changes. Three bodies:
   * - standby (`hero` set, no frame): what the screen waits for, one button at most, and the
   *   three setup steps (USER.cfg line, game running, spawned);
   * - on foot: warnings, then Health and Oxygen large, heart rate, body temperature, gravity;
   * - in a ship: warnings, flight numbers, hull / shields / hydrogen / quantum, the pilot, and
   *   the systems as pills.
   * Layout follows the screen's `@container/tele` (520px and 860px), not the window. Each value
   * is derived here from the frame and passed on as a primitive. Two more layouts in the style
   * block below: a tall page (portrait window, under 860px) stacks into one column with larger
   * numbers and a taller standby block; a very wide one (1500px and up) gives the flight and
   * pilot columns more room and puts the four ship gauges in one row.
   */
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Circle from '@lucide/svelte/icons/circle';
  import CircleDashed from '@lucide/svelte/icons/circle-dashed';
  import CircleX from '@lucide/svelte/icons/circle-x';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Play from '@lucide/svelte/icons/play';
  import Settings from '@lucide/svelte/icons/settings';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Button } from '@/components/ui/button';
  import BigGauge from '@/components/telemetry/BigGauge.svelte';
  import WarningBand from '@/components/telemetry/WarningBand.svelte';
  import type { TelemetryFrame } from '@/lib/contract/telemetry';
  import { annunciators, barWidth, faceLabels, fixed, isLow, pct, shipLabel, systems, type HeroStep, type StatusHero } from '@/lib/telemetry';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let {
    frame,
    hero,
    where,
    starting,
    canStart,
    onstart,
    onsettings,
    class: className = '',
  }: {
    frame: TelemetryFrame | null;
    hero: StatusHero | null;
    where: string | null;
    starting: boolean;
    canStart: boolean;
    onstart: () => void;
    onsettings: () => void;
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
  const warn = $derived(frame ? annunciators(frame.snapshot, frame.raw) : []);
  const sys = $derived(frame && ship ? systems(frame.raw) : []);

  const health = $derived(snap?.vitals.health ?? null);
  const healthValue = $derived(health === null ? null : health / 100);
  const healthText = $derived(health === null ? '—' : `${Math.round(health)}%`);
  const oxygen = $derived(snap?.vitals.oxygen ?? null);
  const oxygenText = $derived(pct(oxygen));
  const heartText = $derived(fixed(snap?.vitals.heart_rate, 0, 'bpm'));
  const tempText = $derived(fixed(snap?.vitals.body_temperature, 1, '°C'));
  const gravityText = $derived(fixed(snap?.vitals.gravity, 2, 'G'));

  const shipName = $derived(shipLabel(ship?.name));
  const className_ = $derived(shipLabel(ship?.class_name));
  /** The game's class name only in Developer mode. */
  const devOn = $derived(!!app.settings?.advanced.developer_mode);
  const mode = $derived(ship?.master_mode ?? null);
  const speedText = $derived(fixed(ship?.speed, 0));
  const vsiText = $derived(fixed(ship?.vsi, 1, 'm/s'));
  const gText = $derived(fixed(ship?.g, 2));
  const gearText = $derived(ship?.gear ?? '—');
  const hull = $derived(ship?.hull ?? null);
  const shield = $derived(ship?.shield ?? null);
  const hydrogen = $derived(ship?.hydrogen_fuel ?? null);
  const quantum = $derived(ship?.quantum_fuel ?? null);
  const boost = $derived(ship?.boost ?? null);
  const faces = $derived(Array.isArray(ship?.shield_faces) ? ship.shield_faces : []);
  const labels = $derived(faceLabels(faces.length));
</script>

{#snippet small(label: string, value: number | null, low: number, hue: string)}
  {@const lowNow = isLow(value, low)}
  <div class="grid min-w-0 gap-1">
    <div class="flex flex-wrap items-baseline justify-between gap-x-2 text-[11.5px]">
      <span class="text-muted-foreground">{label}</span>
      <span class={cn('mono text-[11.5px]', lowNow && 'text-destructive font-semibold')}>{pct(value)}{lowNow ? ' LOW' : ''}</span>
    </div>
    <div class={cn('bg-muted h-1.5 overflow-hidden rounded-full', lowNow && 'ring-destructive ring-1')} role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={value === null ? undefined : Math.round(value * 100)} aria-valuetext={lowNow ? `${pct(value)}, low` : pct(value)}>
      <div class={cn('h-full rounded-full transition-[width] duration-100', hue)} style="width: {barWidth(value)}"></div>
    </div>
  </div>
{/snippet}

{#snippet readout(label: string, text: string)}
  <div class="min-w-0">
    <div class="text-muted-foreground text-[11.5px]">{label}</div>
    <div class="ck-rv mono text-[16px] font-semibold break-words">{text}</div>
  </div>
{/snippet}

{#snippet vitalsRow()}
  <div class="ck-vitals flex flex-wrap gap-x-5 gap-y-1 text-[12px]">
    <span><span class="text-muted-foreground">Heart rate</span> <span class="mono">{heartText}</span></span>
    <span><span class="text-muted-foreground">Body temp</span> <span class="mono">{tempText}</span></span>
    <span><span class="text-muted-foreground">Gravity</span> <span class="mono">{gravityText}</span></span>
  </div>
{/snippet}

<section aria-label="Cockpit" class={cn('bg-card text-card-foreground rounded-xl border', className)}>
  {#if hero}
    <!-- Standby: no frame yet. -->
    <div class="ck-standby tactical-grid grid min-h-[200px] items-center gap-5 rounded-[inherit] px-5 py-5 @min-[860px]/tele:grid-cols-[3fr_2fr]" role="status" aria-live="polite">
      <div class="grid content-center justify-items-start gap-2">
        {#if HeroIcon}<HeroIcon class={cn('size-7', heroTone[hero.tone], hero.tone === 'info' && 'motion-safe:animate-spin')} aria-hidden="true" />{/if}
        <h2 class="max-w-[40ch] text-[22px] leading-tight font-semibold">{hero.title}</h2>
        {#if hero.detail}<p class="text-muted-foreground max-w-prose text-[13px]">{hero.detail}</p>{/if}
        {#if hero.action === 'start'}
          <Button class="mt-1" onclick={onstart} disabled={!canStart || starting}>
            <Play aria-hidden="true" />{starting ? 'Starting…' : 'Start'}
          </Button>
        {:else if hero.action === 'settings'}
          <Button class="mt-1" onclick={onsettings}><Settings aria-hidden="true" />Open Settings</Button>
        {/if}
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
      <WarningBand items={warn} />
      <div class="ck-foot grid gap-3 @min-[860px]/tele:grid-cols-[2.2fr_1fr]">
        <div class="ck-foot-pilot grid content-start gap-3" aria-label="Pilot" role="group">
          <div class="grid grid-cols-1 gap-3 @min-[520px]/tele:grid-cols-2">
            <BigGauge label="Health" value={healthValue} text={healthText} low={0.3} size="xl" hue="em4" />
            <BigGauge label="Oxygen" value={oxygen} text={oxygenText} low={0.2} size="xl" hue="em4" />
          </div>
          <div class="ck-foot-readouts grid grid-cols-1 gap-3 @min-[520px]/tele:grid-cols-3">
            {@render readout('Heart rate', heartText)}
            {@render readout('Body temp', tempText)}
            {@render readout('Gravity', gravityText)}
          </div>
        </div>
        <div class="bg-muted/40 grid content-start gap-1 rounded-lg border px-3 py-2.5">
          <p class="text-muted-foreground max-w-prose text-[13px]">Not in a vehicle.</p>
          {#if where}<p class="text-[12px] break-words"><span class="text-muted-foreground">Where:</span> {where}</p>{/if}
        </div>
      </div>
    </div>
  {:else if frame && ship}
    <!-- In a ship. -->
    <div class="grid gap-3 p-4">
      <div class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
        <h2 class="text-[16px] font-semibold break-words">{shipName ?? 'Ship'}</h2>
        {#if devOn && className_ && className_ !== shipName}<span class="mono text-muted-foreground text-[12px] break-all">{className_}</span>{/if}
        {#if where}<span class="text-muted-foreground text-[12px] break-words">{where}</span>{/if}
      </div>
      <WarningBand items={warn} />
      <div class="ck-ship grid gap-4 @min-[520px]/tele:grid-cols-2 @min-[860px]/tele:grid-cols-[minmax(min-content,1fr)_2.2fr_minmax(min-content,1fr)]">
        <div class="grid min-w-0 content-start gap-3 @min-[520px]/tele:min-w-[224px]" role="group" aria-label="Flight">
          <div>
            <div class="text-muted-foreground text-[12px]">Speed</div>
            <div class="flex flex-wrap items-baseline gap-1.5">
              <span class="ck-speed mono text-[44px] leading-none font-semibold break-words">{speedText}</span>
              <span class="text-muted-foreground text-[12px]">m/s</span>
            </div>
          </div>
          <div class="ck-readouts grid grid-cols-2 gap-x-4 gap-y-2">
            {@render readout('Vertical', vsiText)}
            {@render readout('G', gText)}
            {@render readout('Mode', mode ?? '—')}
            {@render readout('Gear', gearText)}
          </div>
        </div>

        <div class="ck-shipgrp grid content-start gap-3 @min-[520px]/tele:order-last @min-[520px]/tele:col-span-2 @min-[860px]/tele:order-none @min-[860px]/tele:col-span-1" role="group" aria-label="Ship">
          <div class="ck-gauges grid grid-cols-1 gap-3 @min-[520px]/tele:grid-cols-2">
            <BigGauge label="Hull" value={hull} text={pct(hull)} low={0.3} hue="accent-2" />
            <BigGauge label="Shields" value={shield} text={pct(shield)} low={0.1} hue="primary" />
            <BigGauge label="Hydrogen" value={hydrogen} text={pct(hydrogen)} low={0.15} hue="success" />
            <BigGauge label="Quantum" value={quantum} text={pct(quantum)} low={0.15} hue="info" />
          </div>
          {@render small('Boost', boost, 0.1, 'bg-em4')}
          {#if faces.length}
            <div class="grid gap-1.5">
              <div class="grid gap-x-3 gap-y-1.5" style="grid-template-columns: repeat({Math.min(faces.length, 4)}, minmax(0, 1fr))" role="group" aria-label="Shield faces">
                {#each faces as v, i (i)}
                  {@render small(labels[i] ?? `F${i + 1}`, v, 0.1, 'bg-primary')}
                {/each}
              </div>
              <p class="text-muted-foreground max-w-prose text-[11.5px]">Face order is not confirmed for every ship yet: F1, F2… as the game lists them.</p>
            </div>
          {/if}
        </div>

        <div class="ck-pilot grid min-w-0 content-start gap-3 @min-[520px]/tele:min-w-[200px]" role="group" aria-label="Pilot">
          <BigGauge label="Health" value={healthValue} text={healthText} low={0.3} hue="em4" />
          <BigGauge label="Oxygen" value={oxygen} text={oxygenText} low={0.2} hue="em4" />
          {@render vitalsRow()}
        </div>
      </div>
      {#if sys.length}
        <ul aria-label="Systems" class="flex flex-wrap gap-1.5">
          {#each sys as s (s.id)}
            <li class="inline-flex items-center gap-2 rounded-full border px-2.5 py-0.5 text-[12px]">
              <span>{s.label}</span>
              <span class={cn('mono text-[11.5px]', s.on === true ? 'text-success' : s.on === false ? 'text-muted-foreground' : 'text-muted-foreground/60')}>{s.text ?? (s.on === null ? '—' : s.on ? 'ON' : 'OFF')}</span>
            </li>
          {/each}
        </ul>
      {/if}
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
  }
</style>
