<script lang="ts">
  /**
   * Live telemetry -> Now: "Your own screens" (docs/plans/specs/v2-panel-designer.md 5): the way
   * into Cockpit > Designer and Cockpit > Cockpit view from the Live telemetry page, with your
   * screen designs one press away. Draws no panel and polls nothing itself.
   */
  import * as Card from '@/components/ui/card';
  import CollapsibleCard from '@/components/common/CollapsibleCard.svelte';
  import { Button } from '@/components/ui/button';
  import PencilRuler from '@lucide/svelte/icons/pencil-ruler';
  import LayoutDashboard from '@lucide/svelte/icons/layout-dashboard';
  import Play from '@lucide/svelte/icons/play';
  import { designer } from '@/lib/designer/store.svelte';
  import { SHAPE_LABEL } from '@/lib/designer/designs';
  import { VIEW_DESIGN_KEY } from '@/lib/designer/viewer';
  import { app } from '@/lib/stores/app.svelte';

  designer.ensure();
  const designs = $derived(designer.designs.slice(0, 4));
  const mine = $derived(Object.keys(designer.data.panels).length);

  function view(id: string) {
    try {
      localStorage.setItem(VIEW_DESIGN_KEY('main'), id);
    } catch {
      /* storage blocked: the viewer shows the first design */
    }
    app.go('tele-view');
  }
</script>

<CollapsibleCard key="telemetry.designer" aria-labelledby="tele-designer-entry" class="min-w-0">
  <Card.Header>
    <Card.Title id="tele-designer-entry">Your own screens</Card.Title>
    <Card.Description class="text-[12px]">Make panels from these live values, give them a look, and lay them out for a second monitor, a tablet, a phone or a wide touch strip.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3">
    <div class="flex flex-wrap gap-2">
      <Button variant="outline" onclick={() => app.go('tele-designer')}><PencilRuler aria-hidden="true" /> Open the Designer</Button>
      <Button variant="outline" disabled={!designer.designs.length} onclick={() => app.go('tele-view')}><LayoutDashboard aria-hidden="true" /> Cockpit view</Button>
      <span class="text-muted-foreground self-center text-[12px]">{designer.designs.length} {designer.designs.length === 1 ? 'design' : 'designs'}, {mine} {mine === 1 ? 'panel' : 'panels'} of yours</span>
    </div>
    {#if designs.length}
      <ul class="flex flex-wrap gap-2" aria-label="Your screen designs">
        {#each designs as d (d.id)}
          <li><Button size="sm" variant="ghost" onclick={() => view(d.id)}><Play aria-hidden="true" /> {d.name} <span class="text-muted-foreground text-[11px]">{SHAPE_LABEL[d.hints.shape]}</span></Button></li>
        {/each}
      </ul>
    {/if}
  </Card.Content>
</CollapsibleCard>
