<script lang="ts">
  /** The size of an overlay's canvas: one of the player's monitors, the usual stream sizes, or typed. */
  import { Input } from '@/components/ui/input';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import { monitorCanvases } from '@/lib/designer/monitorCanvases';
  import { CANVAS_H, CANVAS_SIZES, CANVAS_W } from '@/lib/designer/overlayDesigns';

  let { w, h, onchange, id }: { w: number; h: number; onchange: (w: number, h: number) => void; id: string } = $props();
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50';
  let typed = $state(false);
  let mine = $state.raw<ReturnType<typeof monitorCanvases>>([]);
  const all = $derived([...mine, ...CANVAS_SIZES]);
  const known = $derived(all.findIndex((s) => s.w === w && s.h === h));
  const own = $derived(typed || known < 0);
  const clamp = (v: string, [lo, hi]: readonly [number, number], d: number) => Math.max(lo, Math.min(hi, Math.round(Number(v)) || d));

  $effect(() => {
    let live = true;
    telemetryApi
      .displayMonitors()
      .then((m) => live && (mine = monitorCanvases(Array.isArray(m?.monitors) ? m.monitors : [])))
      .catch(() => {});
    return () => {
      live = false;
    };
  });
</script>

<div class="grid gap-1">
  <label for="{id}-size" class="text-[12px] font-medium">Canvas size</label>
  <select
    id="{id}-size"
    class={sel}
    value={own ? 'own' : String(known)}
    onchange={(e) => {
      const s = all[Number(e.currentTarget.value)];
      typed = !s;
      if (s) onchange(s.w, s.h);
    }}
  >
    {#if mine.length}
      <optgroup label={mine.length > 1 ? 'Your monitors' : 'Your monitor'}>
        {#each mine as s, i (s.label)}<option value={String(i)}>{s.label}</option>{/each}
      </optgroup>
    {/if}
    <optgroup label="Usual sizes">
      {#each CANVAS_SIZES as s, i (s.label)}<option value={String(mine.length + i)}>{s.label}</option>{/each}
    </optgroup>
    <option value="own">Another size</option>
  </select>
  {#if own}
    <div class="grid grid-cols-2 gap-2">
      <label class="grid gap-1 text-[11.5px]">Width (px)<Input type="number" min={CANVAS_W[0]} max={CANVAS_W[1]} value={w} onchange={(e) => onchange(clamp(e.currentTarget.value, CANVAS_W, w), h)} /></label>
      <label class="grid gap-1 text-[11.5px]">Height (px)<Input type="number" min={CANVAS_H[0]} max={CANVAS_H[1]} value={h} onchange={(e) => onchange(w, clamp(e.currentTarget.value, CANVAS_H, h))} /></label>
    </div>
    <p class="text-muted-foreground text-[11.5px]">Up to {CANVAS_W[1]} each way.</p>
  {/if}
</div>
