<script lang="ts">
  /** One contact sheet: every tile drawn at its real size, shrunk by `zoom`, with its title. Dev only. */
  import CustomPanel from '../../src/components/designer/CustomPanel.svelte';
  import DesignPage from '../../src/components/designer/DesignPage.svelte';
  import { BUILTIN_DESIGNS } from '../../src/lib/designer/builtins/designs';
  import { BUILTIN_PANELS } from '../../src/lib/designer/builtins/index';
  import { lookFor, pageLook, panelFor } from '../../src/lib/designer/viewer';
  import { sampleOf } from './samples';
  import type { SheetPlan } from './plan';

  let { sheet }: { sheet: SheetPlan } = $props();
  const designOf = (id: string) => BUILTIN_DESIGNS.find((b) => b.design.id === id)!.design;
  /** A bright scene of a game: sky, sun and pale ground. */
  const BRIGHT = 'radial-gradient(circle at 70% 20%, #ffffff 0 12%, transparent 40%), linear-gradient(#8fc3ee, #dfeaf0 55%, #e8d9b8 56%, #b99a68)';
</script>

<div style="width: {sheet.width}px; padding: 16px; box-sizing: border-box; display: flex; flex-wrap: wrap; gap: 18px; align-items: flex-start; font: 600 15px 'Inter Variable', sans-serif; color: #d7dde5">
  <h1 style="flex: 0 0 100%; margin: 0; font-size: 20px">{sheet.name}</h1>
  {#each sheet.tiles as t, i (i)}
    {@const s = sampleOf(t.sample)}
    <figure style="margin: 0; display: grid; gap: 4px">
      <figcaption>{t.title}</figcaption>
      <div style="width: {t.w * sheet.zoom}px; height: {t.h * sheet.zoom}px; overflow: hidden">
        <div data-tile={t.title} data-input={t.input} style="width: {t.w}px; height: {t.h}px; transform: scale({sheet.zoom}); transform-origin: 0 0; background: {sheet.backdrop === 'light' ? BRIGHT : '#05070a'}">
          {#if t.kind === 'panel'}
            <CustomPanel panel={BUILTIN_PANELS[t.id]!} look={lookFor(t.look ?? 'hud', {})} sample={s.values} context={s.context} input={t.input} scale={t.scale} preview />
          {:else}
            {@const d = designOf(t.id)}
            <div style="width: 100%; height: 100%; padding: 6px; box-sizing: border-box">
              <DesignPage page={d.pages[t.page]!} look={t.look ? lookFor(t.look, {}) : pageLook(d, t.page, {})} panelOf={(r) => panelFor(r, {})} sample={s.values} context={s.context} input={t.input} gap={t.input === 'touch' ? 8 : 6} preview />
            </div>
          {/if}
        </div>
      </div>
    </figure>
  {/each}
</div>
