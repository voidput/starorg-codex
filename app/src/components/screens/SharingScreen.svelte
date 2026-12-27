<script lang="ts">
  /**
   * Live > Sharing (docs/plans/specs/cockpit-group.md): the ways Live telemetry leaves the
   * game's own window, one short row each: its name, whether it is on, what it does, and the way
   * to its own page (SharePage.svelte), where its switch and settings are. One this build does not
   * have is not listed; one that is not known yet shows no state.
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { SHARE_SCREENS, findNav } from '@/lib/nav';
  import { SHARE_WORDS } from '@/lib/share';
  import { app } from '@/lib/stores/app.svelte';
  import { share } from '@/lib/stores/shareState.svelte';

  share.ensure();
  /** The stream overlay too: while it is off this is where it is turned on (the sidebar lists it with "off"). */
  const ROWS = [...SHARE_SCREENS, 'share-overlay'] as const;
  const TONE = { on: 'success', off: 'muted', attention: 'warning' } as const;
</script>

<div class="grid max-w-[900px] gap-3">
  <p class="text-muted-foreground text-[13px]">Each is off until you turn it on, and each says what it sends.</p>
  <ul class="grid gap-2" aria-label="Ways of sharing">
    {#each ROWS as id (id)}
      {const s = $derived(share.states[id])}
      {#if s.mark !== 'gone'}
        <li class="bg-card flex flex-wrap items-center gap-x-4 gap-y-1 rounded-lg border px-4 py-3">
          <div class="grid min-w-0 flex-1 basis-64 gap-0.5">
            <h2 class="text-[14px] font-medium">{findNav(id).label}</h2>
            <p class="text-muted-foreground text-[12.5px]">{share.line(id)}</p>
          </div>
          <!-- Its place is kept while the state is read, so nothing moves. -->
          <span class="flex min-w-24 justify-end">{#if s.mark !== 'loading'}<ToneBadge tone={TONE[s.mark]} label={SHARE_WORDS[s.mark]} />{/if}</span>
          <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" aria-label="Open {findNav(id).label}" onclick={() => app.go(id)}>Open <ArrowRight aria-hidden="true" /></Button>
        </li>
      {/if}
    {/each}
  </ul>
</div>
