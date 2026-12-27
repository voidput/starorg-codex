<script lang="ts">
  /** Navigation's options are the plugin's own (PluginPage); the guidance is on its page. */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import { app } from '@/lib/stores/app.svelte';
</script>

<p class="text-muted-foreground max-w-[90ch] px-1 text-[12.5px]">
  It uses places and planet data that come with the app. It knows where you are only from a /showlocation line, which you paste or let it pick up below. It keeps that in memory until you jump, respawn or close the app, and shows it outside its own page only where you allow it. It is never saved or sent to the relay, and never on a stream.
  <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={() => app.go('nav')}>Open Navigation <ArrowRight aria-hidden="true" /></Button>
</p>
