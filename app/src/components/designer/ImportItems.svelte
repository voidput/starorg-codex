<script lang="ts">
  /**
   * What an import holds, item by item: each panel's buttons as the label beside the real action
   * (relabelled and dangerous ones marked), dangerous buttons removed, identity bindings, what
   * needs a newer version; each look's contrast failures. Used by Import (ImportDialog.svelte), by an assistant's draft (AssistantDraft.svelte)
   * and by the preview of a content pack (PackPreviewDialog.svelte), which also draws each one
   * with the app's own drawing (`draw`: sample data, inert, nothing presses).
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import CustomPanel from './CustomPanel.svelte';
  import LookDrawing from './LookPreview.svelte';
  import './designer.css';
  import '@/lib/designer/wheelMenu';
  import { signalWords } from '@/lib/designer/catalog';
  import { BUILTIN_LOOKS } from '@/lib/designer/look';
  import { failureWords } from '@/lib/designer/lookEdit';
  import { isPressPath, signalsOf } from '@/lib/designer/panel';
  import { isPositionSignal } from '@/lib/designer/values';
  import { switchLine } from '@/lib/designer/appSwitch';
  import type { LookPreview, PanelPreview } from '@/lib/designer/share';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { panels, looks, draw = null, lookNote = 'It imports as it is; it cannot be saved from the look editor until these are fixed.' }: { panels: PanelPreview[]; looks: LookPreview[]; draw?: TelemetrySignals | null; lookNote?: string } = $props();

  /** Parts left out or adjusted, besides the dangerous buttons named above. */
  const adjusted = (p: PanelPreview) => p.issues.filter((i) => i.code !== 'dangerous_removed').length;
</script>

{#each panels as p (p.index)}
  <div class="grid gap-1 border-t pt-2 first:border-t-0 first:pt-0">
    <h4 class="text-[12.5px] font-semibold">Panel: {p.name}</h4>
    {#if draw}<div class="h-[170px] max-w-[320px]" inert><CustomPanel panel={p.panel} look={BUILTIN_LOOKS.hud} sample={draw} input="pointer" preview /></div>{/if}
    {#if p.buttons.length}
      <p class="text-muted-foreground text-[11.5px]">Buttons: what each shows, and the action it really presses.</p>
      <ul class="grid gap-0.5 text-[12.5px]">
        {#each p.buttons as b (b.path)}
          <li class="flex flex-wrap items-center gap-1.5">
            <span>"{b.label}":</span>
            <span class="font-semibold">{b.actionName}</span>
            <span class="mono text-muted-foreground text-[11px]">{b.action}</span>
            {#if b.relabelled}<span class="text-warning rounded border border-current px-1 text-[10.5px] font-semibold">RELABELLED</span>{/if}
            {#if b.dangerous}<span class="text-destructive rounded border border-current px-1 text-[10.5px] font-semibold">DANGEROUS: {isPressPath(b.path) ? 'HELD FOR 1 SECOND FIRST' : 'ASKS EVERY TIME'}</span>{/if}
            {#if p.unlisted.includes(b.action)}<span class="text-muted-foreground text-[11px]">(the game does not list it now: shown disabled)</span>{/if}
          </li>
        {/each}
      </ul>
    {/if}
    {#if p.switches.length}
      <p class="text-[12.5px]">{switchLine(p.switches)}</p>
    {/if}
    {#if p.removed.length}
      <p class="text-destructive flex items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> Removed dangerous buttons: {p.removed.map((b) => `"${b.label}" → ${b.actionName}`).join('; ')}</p>
    {/if}
    {#if p.identity.length}
      <p class="text-[12.5px]">Binds who you are: {p.identity.filter((x) => x.signal).map((x) => signalWords(x.signal)).join(', ')}. These read "Not shown here" on every screen.</p>
    {/if}
    {#if signalsOf(p.panel).some(isPositionSignal)}
      <p class="text-[12.5px]">Shows where you are in the game. It stays hidden until you allow it in Settings > Add-ons > Plugins > Navigation, and a stream overlay never gets it.</p>
    {/if}
    {#if p.newer.length}
      <p class="text-warning text-[12.5px]">Needs a newer version: {p.newer.map((n) => (n.what === 'more' ? `${n.count} more` : n.name)).join(', ')}.</p>
    {/if}
    {#if adjusted(p)}<p class="text-muted-foreground text-[12px]">{adjusted(p) === 1 ? '1 part was not valid and was' : `${adjusted(p)} parts were not valid and were`} left out or adjusted.</p>{/if}
    {#if !p.buttons.length && !p.switches.length && !p.removed.length && !p.identity.length && !p.newer.length && !p.issues.length}<p class="text-success text-[12.5px]">{p.panel.elements.length} elements. No buttons, nothing about who you are, nothing that needs a newer version.</p>{/if}
  </div>
{/each}
{#each looks as l (l.index)}
  <div class="grid gap-1 border-t pt-2 first:border-t-0 first:pt-0">
    <h4 class="text-[12.5px] font-semibold">Look: {l.name}</h4>
    {#if draw}<LookDrawing look={l.look} sample={draw} height={150} compact />{/if}
    {#if l.failures.length}
      <ul class="text-warning text-[12.5px]">
        {#each l.failures as f, i (i)}
          <li>{f.kind === 'contrast' ? `${f.fg} on ${f.bg}: ${f.ratio}:1, needs ${f.need}:1` : f.kind === 'tones' ? `${f.a} and ${f.b} too alike (${f.distance}, needs ${f.need})` : f.kind === 'palette' ? failureWords(f) : `surface ${Math.round(f.alpha * 100)} % opaque, needs ${Math.round(f.need * 100)} %`}</li>
        {/each}
      </ul>
      <p class="text-muted-foreground text-[11.5px]">{lookNote}</p>
    {:else}
      <p class="text-success text-[12.5px]">Contrast and tones pass.</p>
    {/if}
  </div>
{/each}
