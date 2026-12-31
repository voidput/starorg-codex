<script lang="ts">
  /**
   * The links a sandboxed plugin takes and the buttons it offers, on its own page
   * (docs/plans/specs/plugin-sandbox.md, section 22.16). The labels are the package's words, in
   * quotes; beside a button stands where it leads. Only a press opens anything.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import { Button } from '@/components/ui/button';
  import PluginSection from './PluginSection.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { pluginLinksApi, type PluginLink, type PluginLinks, type PluginOpen } from '@/lib/contract/pluginlinks';
  import { OPEN_SCREEN_ID, OPEN_SCREEN_LABEL } from '@/lib/openlink';
  import { exampleLink, linksSummary, paramText } from '@/lib/pluginLinks';
  import { app } from '@/lib/stores/app.svelte';
  import { pluginLink } from '@/lib/stores/pluginLink.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  /** `ownId`: the id inside the package; null while it is not known. `version`: changes with the installed copy and its state. */
  let { id, ownId, version }: { id: string; ownId: string | null; version: string } = $props();

  let d = $state.raw<PluginLinks | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  const links = $derived(Array.isArray(d?.links) ? d.links : []);
  const opens = $derived(Array.isArray(d?.opens) ? d.opens : []);

  $effect(() => {
    void version;
    // A question that closed may have allowed a link for good.
    if (pluginLink.question) return;
    let gone = false;
    pluginLinksApi.list(id).then(
      (l) => void (gone || (d = l)),
      () => void (gone || (d = null)),
    );
    return () => void (gone = true);
  });

  async function run(f: () => Promise<void>) {
    busy = true;
    error = null;
    try {
      await f();
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      busy = false;
    }
  }
  const askAgain = (l: PluginLink) => run(async () => void (d = await pluginLinksApi.askAgain(id, l.name)));
  const open = (o: PluginOpen) =>
    run(async () => {
      try {
        const { screen } = await pluginLinksApi.open(id, o.name, d?.file ?? '');
        if (screen) app.go(OPEN_SCREEN_ID[screen]);
      } catch (e) {
        // Another copy may be installed now: show its buttons.
        d = await pluginLinksApi.list(id).catch(() => d);
        throw e;
      }
    });
  async function copy(l: PluginLink) {
    try {
      await navigator.clipboard.writeText(exampleLink(ownId!, l));
      toast('success', 'Example link copied');
    } catch {
      toast('error', 'Could not copy the link');
    }
  }
</script>

{#if opens.length || links.length}
  <PluginSection title="Links" summary={linksSummary(links.length, opens.length)} open={opens.length > 0}>
    {#if error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}
    {#if opens.length}
      <ul class="grid gap-2" data-plugin-opens>
        {#each opens as o (o.name)}
          <li class="flex flex-wrap items-center gap-x-3 gap-y-1">
            <Button size="sm" variant="outline" class="h-auto min-h-7 max-w-full whitespace-normal pointer-coarse:min-h-11" disabled={busy} onclick={() => void open(o)}>
              <bdi>{o.label}</bdi>{#if o.address}<ExternalLink aria-hidden="true" />{/if}
            </Button>
            <span class="text-muted-foreground min-w-0 text-[12px] break-all">{o.address ? `Opens ${o.address} in your browser` : o.screen ? `Opens ${OPEN_SCREEN_LABEL[o.screen]}` : ''}</span>
          </li>
        {/each}
      </ul>
    {/if}
    {#if links.length}
      <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">Links other programs and websites can open for this plugin. StarOrg Codex asks you each time, unless you allowed one that only opens this page.</p>
      <ul class="grid gap-2" data-plugin-links>
        {#each links as l (l.name)}
          <li class="grid gap-1.5 rounded-lg border px-3 py-2.5" data-link={l.name}>
            <p class="text-[13px] font-medium break-words">“<bdi>{l.label}</bdi>” <span class="text-muted-foreground mono text-[12px] font-normal">{l.name}</span></p>
            {#if l.opens_page}
              <p class="text-muted-foreground text-[12px]">It only opens this page. {l.always ? 'You always allow it.' : ''}</p>
            {:else if l.params.length}
              <dl class="text-muted-foreground grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-0.5 text-[12px]">
                {#each l.params as p (p.name)}<dt class="mono">{p.name}</dt><dd class="break-words">{paramText(p)}</dd>{/each}
              </dl>
            {/if}
            <div class="flex flex-wrap gap-2 empty:hidden">
              {#if ownId}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" aria-label="Copy example link for {l.name}" onclick={() => void copy(l)}><Copy aria-hidden="true" /> Copy example link</Button>{/if}
              {#if l.always}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void askAgain(l)}>Ask me again</Button>{/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </PluginSection>
{/if}
