<script lang="ts">
  /** The size of an overlay's canvas: the usual stream sizes, or typed. */
  import { Input } from '@/components/ui/input';
  import { CANVAS_H, CANVAS_SIZES, CANVAS_W } from '@/lib/designer/overlayDesigns';

  let { w, h, onchange, id }: { w: number; h: number; onchange: (w: number, h: number) => void; id: string } = $props();
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50';
  let typed = $state(false);
  const known = $derived(CANVAS_SIZES.findIndex((s) => s.w === w && s.h === h));
  const own = $derived(typed || known < 0);
  const clamp = (v: string, [lo, hi]: readonly [number, number], d: number) => Math.max(lo, Math.min(hi, Math.round(Number(v)) || d));
</script>

<div class="grid gap-1">
  <label for="{id}-size" class="text-[12px] font-medium">Canvas size</label>
  <select
    id="{id}-size"
    class={sel}
    value={own ? 'own' : String(known)}
    onchange={(e) => {
      const s = CANVAS_SIZES[Number(e.currentTarget.value)];
      typed = !s;
      if (s) onchange(s.w, s.h);
    }}
  >
    {#each CANVAS_SIZES as s, i (s.label)}<option value={String(i)}>{s.label}</option>{/each}
    <option value="own">Another size</option>
  </select>
  {#if own}
    <div class="grid grid-cols-2 gap-2">
      <label class="grid gap-1 text-[11.5px]">Width (px)<Input type="number" min={CANVAS_W[0]} max={CANVAS_W[1]} value={w} onchange={(e) => onchange(clamp(e.currentTarget.value, CANVAS_W, w), h)} /></label>
      <label class="grid gap-1 text-[11.5px]">Height (px)<Input type="number" min={CANVAS_H[0]} max={CANVAS_H[1]} value={h} onchange={(e) => onchange(w, clamp(e.currentTarget.value, CANVAS_H, h))} /></label>
    </div>
  {/if}
</div>
