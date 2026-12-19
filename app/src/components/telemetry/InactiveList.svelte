<script lang="ts">
  /**
   * The Live screen's "Not active" list: one short row per section that has nothing to show
   * yet (a switch is off, or no frame came), in place of an empty card each. Rows for a
   * switch get a Settings button. Renders nothing when every section is a card.
   */
  import Bell from '@lucide/svelte/icons/bell';
  import Braces from '@lucide/svelte/icons/braces';
  import ClipboardList from '@lucide/svelte/icons/clipboard-list';
  import ChartLine from '@lucide/svelte/icons/chart-line';
  import Disc from '@lucide/svelte/icons/disc';
  import ScrollText from '@lucide/svelte/icons/scroll-text';
  import Zap from '@lucide/svelte/icons/zap';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import type { InactiveRow, SectionId } from '@/lib/telemetry';

  let { rows, onsettings }: { rows: InactiveRow[]; onsettings: () => void } = $props();

  const icons = { alerts: Bell, actions: Zap, history: ChartLine, gamelog: ScrollText, missions: ClipboardList, recordings: Disc, raw: Braces } satisfies Record<SectionId, unknown>;
  const list = $derived(Array.isArray(rows) ? rows : []);
</script>

{#if list.length}
  <Card.Root size="sm" aria-labelledby="tele-inactive">
    <Card.Header><Card.Title id="tele-inactive">Not active</Card.Title></Card.Header>
    <Card.Content>
      <ul class="grid gap-1.5">
        {#each list as row (row.id)}
          {@const Icon = icons[row.id]}
          <li class="flex flex-wrap items-center gap-x-2.5 gap-y-1 rounded-md border px-2.5 py-1.5">
            <Icon class="text-muted-foreground size-4 shrink-0" aria-hidden="true" />
            <span class="text-[13px] font-medium">{row.label}</span>
            <span class="text-muted-foreground min-w-0 flex-1 basis-48 text-[12px]">{row.text}</span>
            {#if row.settings}
              <Button size="xs" variant="outline" aria-label="Settings for {row.label}" onclick={onsettings}>Settings</Button>
            {/if}
          </li>
        {/each}
      </ul>
    </Card.Content>
  </Card.Root>
{/if}
