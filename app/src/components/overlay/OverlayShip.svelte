<script lang="ts">
  /**
   * The ship in the graphic look (docs/plans/specs/obs-overlay.md, "Graphic style"), in a frame:
   * - `part = all`, `shape = row` (Ship status bar, and `full`): class, a small shield diagram,
   *   hull, H2 and QT fuel, speed and G, the quantum ring while it runs, the system chips.
   * - `part = all`, `shape = card` (Ship card): class and speed on top, the shield diagram beside
   *   hull and both fuels, the system chips below.
   * - `shields`, `hull_fuel`, `speed`: one element alone (its own preset and URL).
   * On foot: hidden, or (whole bar only, `foot=show`) health and oxygen. Values only from the
   * projected `bar`. Boarding or leaving the ship fades the new frame in once the overlay has
   * settled (lib/overlay/motion.ts; never when the page opens). The old one goes at once, so the
   * two never stand side by side.
   */
  import OverlayMeter from './OverlayMeter.svelte';
  import OverlayQtRing from './OverlayQtRing.svelte';
  import OverlayShieldDiagram from './OverlayShieldDiagram.svelte';
  import OverlaySpeed from './OverlaySpeed.svelte';
  import OverlaySystems from './OverlaySystems.svelte';
  import { overlayBarExtras, overlayBarTitle, type BarPart } from '@/lib/overlay/items';
  import { LOW } from '@/lib/overlay/low';
  import { qtRing } from '@/lib/overlay/graphic';
  import { part as appear } from '@/lib/overlay/motion';
  import { fixed } from '@/lib/telemetryFormat';
  import type { BarData } from '@/lib/overlay/types';

  let { bar, part, shape, showFoot, hits, peak, pos }: { bar: BarData | null; part: BarPart; shape: 'row' | 'card'; showFoot: boolean; hits: number[]; peak: number; pos: 'left' | 'center' | 'right' } = $props();

  const inShip = $derived(bar?.mode === 'ship');
  const foot = $derived(!!bar && bar.mode === 'foot' && showFoot && part === 'all');
  const title = $derived(overlayBarTitle(bar));
  const extras = $derived(overlayBarExtras(bar));
  const pilot = $derived(bar?.seat_pilot !== false);
  const qt = $derived(qtRing(bar));
</script>

{#if bar && inShip}
  <div class="ov-w ovg-frame ovg-ship" data-part={part} data-shape={shape} data-maker-pos={pos} data-widget={part === 'all' ? 'bar' : part} in:appear>
    {#if part === 'shields'}
      <OverlayShieldDiagram {bar} {hits} size="big" />
    {:else if part === 'hull_fuel'}
      <div class="ovg-meters">
        <OverlayMeter label="Hull" value={bar.hull} low={LOW.hull} kind="hull" />
        <OverlayMeter label="H2" value={bar.hydrogen} low={LOW.hydrogen} kind="tank" known={pilot} />
        <OverlayMeter label="QT fuel" value={bar.quantum_fuel} low={LOW.quantum_fuel} kind="tank" known={pilot} />
      </div>
    {:else if part === 'speed'}
      <div class="ovg-speed-part">
        <OverlaySpeed speed={bar.speed} g={bar.g} {peak} size="big" />
        <OverlayQtRing {bar} />
      </div>
    {:else if shape === 'card'}
      <div class="ovg-card-head">
        <div class="ov-title">{title ?? 'Ship'}</div>
        <div class="ovg-mval">{fixed(bar.speed, 0, 'm/s')}</div>
      </div>
      {#if extras.length}
        <div class="ovg-card-extra">
          {#each extras as x (x)}<span class="ov-extra">{x}</span>{/each}
        </div>
      {/if}
      <div class="ovg-card-body">
        <OverlayShieldDiagram {bar} {hits} size="card" />
        <div class="ovg-meters">
          <OverlayMeter label="Hull" value={bar.hull} low={LOW.hull} kind="hull" />
          <OverlayMeter label="H2" value={bar.hydrogen} low={LOW.hydrogen} kind="tank" known={pilot} />
          <OverlayMeter label="QT fuel" value={bar.quantum_fuel} low={LOW.quantum_fuel} kind="tank" known={pilot} />
        </div>
      </div>
      {#if qt || bar.systems}
        <div class="ovg-card-foot">
          <OverlaySystems {bar} />
          {#if qt}<span class="ovg-mval">{qt.word === 'QT' ? `QT ${qt.eta ?? ''}`.trim() : qt.word === 'ALIGN' ? 'QT aligning' : 'QT spooling'}</span>{/if}
        </div>
      {/if}
    {:else}
      {#if title || extras.length}
        <div class="ovg-row-title">
          {#if title}<div class="ov-title">{title}</div>{/if}
          {#each extras as x (x)}<div class="ov-extra">{x}</div>{/each}
        </div>
      {/if}
      <OverlayShieldDiagram {bar} {hits} size="mini" />
      <div class="ovg-row-meter" data-m="hull"><OverlayMeter label="Hull" value={bar.hull} low={LOW.hull} kind="hull" /></div>
      <div class="ovg-row-meter"><OverlayMeter label="H2" value={bar.hydrogen} low={LOW.hydrogen} kind="tank" known={pilot} /></div>
      <div class="ovg-row-meter"><OverlayMeter label="QT fuel" value={bar.quantum_fuel} low={LOW.quantum_fuel} kind="tank" known={pilot} /></div>
      <OverlaySpeed speed={bar.speed} g={bar.g} {peak} size="mini" />
      <OverlayQtRing {bar} />
      <OverlaySystems {bar} />
    {/if}
  </div>
{:else if bar && foot}
  <div class="ov-w ovg-frame ovg-ship" data-part="foot" data-shape={shape} data-maker-pos={pos} data-widget="bar" in:appear>
    <div class="ovg-meters ovg-foot">
      <OverlayMeter label="Health" value={bar.health} low={LOW.health} kind="hull" />
      <OverlayMeter label="Oxygen" value={bar.oxygen} low={LOW.oxygen} kind="tank" />
    </div>
  </div>
{/if}
