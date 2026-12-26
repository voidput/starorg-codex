<script lang="ts">
  /**
   * "Open in Lab" for one item: its StarOrg Lab page (missiles, armor, FPS weapons), in the
   * browser. Shown only when the target channel's game data says the Lab has a page for it.
   */
  import FlaskRound from '@lucide/svelte/icons/flask-round';
  import { Button } from '@/components/ui/button';
  import { api } from '@/lib/contract/client';
  import type { LabTarget } from '@/lib/contract/types';
  import { labHas, labItemHint } from '@/lib/lab';
  import { openLab } from '@/lib/links';
  import { guard } from '@/lib/loadstate';
  import { app } from '@/lib/stores/app.svelte';

  let {
    record,
    size = 'sm',
    variant = 'outline',
    class: className = '',
  }: {
    /** The item's class name, or a blueprint's record. */
    record: string;
    size?: 'xs' | 'sm';
    variant?: 'outline' | 'ghost';
    class?: string;
  } = $props();

  let found = $state.raw<{ channel: string; to: LabTarget } | null>(null);
  const seq = guard();
  $effect(() => {
    const target = app.target;
    void app.targetKey;
    const what = record;
    const live = seq.next();
    found = null;
    if (!target || !labHas(target.channel) || !what) return;
    void api
      .labItem({ target: { install: target.install, channel: target.channel }, record: what })
      .then((to) => {
        if (live() && to) found = { channel: target.channel, to };
      })
      // No link is the answer for anything that goes wrong: the button is an extra.
      .catch(() => {});
    return () => seq.drop();
  });
</script>

{#if found}
  {@const f = found}
  <Button {size} {variant} class={className} title={labItemHint(f.to)} onclick={() => void openLab(f.channel, f.to)}><FlaskRound aria-hidden="true" /> Open in Lab</Button>
{/if}
