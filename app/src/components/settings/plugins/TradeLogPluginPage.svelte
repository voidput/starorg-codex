<script lang="ts">
  /** The Trade log has no options: its page has the trades, the older logs and Clear. */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import { app } from '@/lib/stores/app.svelte';
</script>

<p class="text-muted-foreground max-w-[90ch] px-1 text-[12.5px]">
  It reads your buys and sells from Game.log and keeps them in one file on this PC: 5,000 trades and 2 MB at most. It works with Live telemetry off, and reads older game logs only when you press the button on its page. It shows amounts on that page only and sends them nowhere. Turning it off stops the reading and keeps the file; Clear on its page deletes the trades.
  <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={() => app.go('trades')}>Open Trade log <ArrowRight aria-hidden="true" /></Button>
</p>
