<script lang="ts">
  /**
   * The way into setup from the page it is about: opens the wizard at one thing (`only`), or all
   * of it. The page keeps its own controls; this is the guided way to the same settings.
   */
  import Wand from '@lucide/svelte/icons/wand-sparkles';
  import { Button, type ButtonProps } from '@/components/ui/button';
  import type { OnlyId } from '@/components/wizard/features';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let { only = null, label = 'Set up with the guide', variant = 'link', class: cls = '', id }: { only?: OnlyId | null; label?: string; variant?: ButtonProps['variant']; class?: string; id?: string } = $props();
</script>

<Button {id} {variant} size="sm" class={cn('w-fit shrink-0 pointer-coarse:min-h-11', variant === 'link' && 'px-0', cls)} data-setup={only ?? 'all'} onclick={() => app.openWizard(only)}><Wand aria-hidden="true" /> {label}</Button>
