<script lang="ts">
  /**
   * The header row over a cockpit's page (lib/designer/headers.ts): a panel one row high in the
   * page's look, high enough that its keys take a finger. On a narrow screen it leaves out its
   * least important parts.
   */
  import type { FollowPage } from '@/lib/followPage';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { surfaceScale } from '@/lib/designer/fit';
  import { fitHeader } from '@/lib/designer/headers';
  import type { Look } from '@/lib/designer/look';
  import type { Panel } from '@/lib/designer/panel';
  import type { InputKind } from '@/lib/designer/shapes';
  import CustomPanel from './CustomPanel.svelte';

  let { panel, look, input, w, h, sample = undefined, context = null, preview = false, hidePc = undefined }: { panel: Panel; look: Look; input: InputKind; /** The screen's size, CSS px. */ w: number; h: number; sample?: TelemetrySignals | null; context?: FollowPage | null; preview?: boolean; hidePc?: boolean } = $props();

  const scale = $derived(surfaceScale(w, h));
</script>

<div class="dz-header shrink-0 px-1.5 pt-1.5" role="group" aria-label="Header row" style:height="{Math.round((input === 'touch' ? 62 : 56) * scale)}px">
  <CustomPanel panel={fitHeader(panel, w - 24)} {look} {input} {sample} {context} {preview} {scale} {hidePc} />
</div>
