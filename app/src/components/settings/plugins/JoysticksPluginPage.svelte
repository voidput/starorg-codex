<script lang="ts">
  /** Joystick slots has no settings of its own: the slots and the saved order are on the Joysticks page. */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import { TEXT } from '@/lib/joysticks';
  import { app } from '@/lib/stores/app.svelte';
</script>

<p class="text-muted-foreground max-w-[90ch] px-1 text-[12.5px]">
  {TEXT.reads} The names of your sticks stay on this PC.
  <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={() => app.go('joysticks')}>Open Joysticks <ArrowRight aria-hidden="true" /></Button>
</p>
