<script lang="ts">
  /** Navigation has no settings of its own yet: everything is on its page. */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import { app } from '@/lib/stores/app.svelte';
</script>

<p class="text-muted-foreground max-w-[90ch] px-1 text-[12.5px]">
  It uses places and planet data that come with the app. It knows where you are only if you paste a /showlocation line, does not keep that, and sends nothing.
  <Button size="xs" variant="link" class="h-auto p-0 align-baseline pointer-coarse:min-h-11" onclick={() => app.go('nav')}>Open Navigation <ArrowRight aria-hidden="true" /></Button>
</p>
