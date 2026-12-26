<script lang="ts">
  /**
   * The preview before a pack is added (v2-content-packs.md section 5): name, author, licence,
   * each item it adds (sounds with Play), what is skipped and why, and kinds this version does
   * not know. Nothing is written until Add: then the copy that was checked is installed. An
   * installed copy of the same id is replaced only after its own tick box.
   *
   * Looks and panels are read as an import (lib/designer/packItems.ts) and drawn with the app's
   * own drawing on sample data, inert, with the import preview's parts (ImportItems.svelte): each
   * button's label beside the action it really presses, dangerous ones removed, contrast
   * failures, what needs a newer version. One that does not read says why.
   */
  import Play from '@lucide/svelte/icons/play';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import { Button } from '@/components/ui/button';
  import { bytesText, installAction, packByline, previewNotes, previewRows } from '@/lib/packs';
  import { playPack } from '@/lib/packPlay';
  import { packs } from '@/lib/stores/packs.svelte';
  import { packsApi, type PackDocument } from '@/lib/contract/packs';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import { toContractError } from '@/lib/contract/client';
  import PackOverlayPreview from './PackOverlayPreview.svelte';
  import PackScreenPreview from './PackScreenPreview.svelte';
  import ImportItems from '@/components/designer/ImportItems.svelte';
  import { readPackDocs } from '@/lib/designer/packItems';
  import { sampleValues } from '@/lib/designer/viewer';

  const p = $derived(packs.preview);
  const action = $derived(p ? installAction(p) : null);
  let playError = $state<string | null>(null);

  const sample = sampleValues('ship', 30);
  let docs = $state.raw<PackDocument[] | null>(null);
  let docsError = $state<string | null>(null);
  let game = $state.raw<ReadonlySet<string> | null>(null);
  const token = $derived(p?.token ?? null);
  const hasDocs = $derived(!!p?.pack.docs.length);
  $effect(() => {
    const t = token;
    docs = null;
    docsError = null;
    if (!t || !hasDocs) return;
    let live = true;
    Promise.all([packsApi.documents('look', t), packsApi.documents('panel', t), packsApi.documents('mfd', t), packsApi.documents('overlay', t)])
      .then((r) => live && (docs = r.flat()))
      .catch((e) => live && (docsError = toContractError(e).message));
    telemetryApi
      .actions()
      .then((a) => live && (game = a.actions.length ? new Set(a.actions.map((x) => x.action_name)) : null))
      .catch(() => live && (game = null));
    return () => {
      live = false;
    };
  });
  // A look and a panel may share a file name: read apart, or one would refuse the other.
  const items = $derived(docs ? (['look', 'panel', 'mfd', 'overlay'] as const).flatMap((k) => readPackDocs(docs!.filter((d) => d.kind === k).map((d, i) => ({ ...d, id: `preview-${k}-${i}` })), { gameActions: game })) : []);
  const panels = $derived(items.flatMap((it, i) => (it.panel ? [{ ...it.panel, index: i }] : [])));
  const looks = $derived(items.flatMap((it, i) => (it.look ? [{ ...it.look, index: i }] : [])));
  const screens = $derived(items.flatMap((it) => (it.screen ? [{ ref: it.ref, screen: it.screen }] : [])));
  const overlays = $derived(items.flatMap((it) => (it.overlay ? [{ ref: it.ref, overlay: it.overlay }] : [])));
  const unread = $derived(items.filter((it) => it.error));

  async function play(alert: string, sha: string) {
    if (!p) return;
    playError = null;
    try {
      await playPack(p.pack.info.id, alert, sha, p.token);
    } catch (e) {
      playError = e instanceof Error ? e.message : String(e);
    }
  }
</script>

{#if p && action}
  <ActionDialog
    bind:open={() => packs.preview !== null, (v) => { if (!v) void packs.cancel(); }}
    title="Add {p.pack.info.name}?"
    description="What this pack holds, as checked. Nothing is written until you add it."
    confirmLabel={action.label}
    busyLabel="Adding…"
    ack={action.kind === 'replace' ? `Replace the installed ${p.installed}` : null}
    disabledReason={action.kind === 'same' ? action.note : null}
    wide={hasDocs}
    onconfirm={() => packs.install(action.kind === 'replace')}
  >
    <div class="grid gap-1 text-[12.5px]" data-pack-preview>
      <p><span class="font-semibold">{p.pack.info.name}</span> <span class="text-muted-foreground">{packByline(p.pack)} · {bytesText(p.bytes)} · from a {p.origin}</span></p>
      {#if p.pack.info.about}<p>{p.pack.info.about}</p>{/if}
      {#if !p.pack.info.author || !p.pack.info.license}
        <p class="text-muted-foreground">{!p.pack.info.author && !p.pack.info.license ? 'No author or licence given.' : !p.pack.info.author ? 'No author given.' : 'No licence given.'}</p>
      {/if}
    </div>
    <ul class="grid max-h-40 gap-0.5 overflow-y-auto rounded-md border p-2 text-[12.5px]" aria-label="What it adds">
      {#each previewRows(p.pack) as r (r.kind + r.label + r.sha256)}
        <li class="flex items-center gap-2 pointer-coarse:min-h-11">
          {#if r.alert}
            <Button variant="ghost" size="icon-xs" class="pointer-coarse:size-11" aria-label="Play {r.label}" title="Play" onclick={() => void play(r.alert!, r.sha256)}><Play aria-hidden="true" /></Button>
          {:else}
            <span class="inline-block w-6" aria-hidden="true"></span>
          {/if}
          <span class="min-w-0 flex-1 truncate">{r.label}</span>
          <span class="text-muted-foreground shrink-0">{r.detail}</span>
        </li>
      {/each}
    </ul>
    {#if hasDocs}
      <section class="grid max-h-[40dvh] gap-3 overflow-y-auto rounded-md border p-3" aria-label="Its screens, overlays, looks and panels, drawn with sample data">
        {#if docsError}<p class="text-destructive text-[12.5px]" role="alert">They could not be drawn: {docsError}</p>
        {:else if !docs}<p class="text-muted-foreground text-[12.5px]">Drawing what it holds…</p>{/if}
        {#each screens as x (x.ref)}<PackScreenPreview screen={x.screen} {sample} />{/each}
        {#each overlays as x (x.ref)}<PackOverlayPreview overlay={x.overlay} {sample} />{/each}
        <ImportItems {panels} {looks} draw={sample} lookNote="It can be used as it is; a copy cannot be saved from the look editor until these are fixed." />
        {#each unread as it (it.ref)}<p class="text-destructive text-[12.5px]">{it.kind === 'look' ? 'Look' : it.kind === 'screen' ? 'Screen' : it.kind === 'overlay' ? 'Overlay' : 'Panel'} {it.name} cannot be used: {it.error}</p>{/each}
      </section>
    {/if}
    {#if playError}<p role="status" class="text-warning text-[12px]">It did not play: {playError}</p>{/if}
    {#if action.kind === 'replace'}<p class="text-[12.5px]">{action.note}</p>{/if}
    <ul class="text-muted-foreground grid gap-0.5 text-[12px]">
      {#each previewNotes(p) as n, i (i)}<li class={n.startsWith('Skipped') ? 'text-warning' : ''}>{n}</li>{/each}
    </ul>
  </ActionDialog>
{/if}
