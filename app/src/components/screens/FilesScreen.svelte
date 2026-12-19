<script lang="ts">
  /**
   * Files (addendum 7.16): the channel's Data.p4k as a folder tree, read only. Folder listings
   * come 500 at a time; search matches every word of the path. A file shows a preview: textures
   * as PNG (a mip at most 1024 px a side), CryXML and XML as text, WEM sounds with a play
   * button. Extract copies the selected file or the current folder to a folder you pick
   * (optionally textures as PNG and CryXML as XML); never into the game folder. Opening the
   * screen only asks for the asset worker's status: it starts on "Open game data" (or by itself
   * when it was opened for this channel this session) and stops after 5 idle minutes. The
   * listing is windowed (only the rows in view are drawn).
   * A geometry file (.cga/.cgf/.skin/.chr/.cdf) offers "Open owning record" (7.17): the
   * explorer's index knows which entities name it.
   */
  import { untrack } from 'svelte';
  import Folder from '@lucide/svelte/icons/folder';
  import FileIcon from '@lucide/svelte/icons/file';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import Download from '@lucide/svelte/icons/download';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import Power from '@lucide/svelte/icons/power';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import JobProgress from '@/components/common/JobProgress.svelte';
  import VirtualList from '@/components/common/VirtualList.svelte';
  import { guard } from '@/lib/loadstate';
  import { OPEN_COST, openPlan } from '@/lib/lazyopen';
  import { assetApi, bytesText, PERSONAL_USE, soundId, type AssetPreview, type AssetStatus, type FileEntry } from '@/lib/contract/assets';
  import { toContractError, type ContractError } from '@/lib/contract/client';
  import { app } from '@/lib/stores/app.svelte';
  import { dev } from '@/lib/stores/dev.svelte';
  import { devApi, type SearchHit } from '@/lib/contract/dev';
  import Link from '@lucide/svelte/icons/link';
  import { player } from '@/lib/stores/assets.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { int } from '@/lib/format';
  import { cn } from '@/lib/utils';
  import { reminderText } from '@/lib/memory';
  import { ensureMemory, memory } from '@/lib/stores/memory.svelte';
  $effect(() => ensureMemory());

  const PAGE = 500;
  const ROW = 28;
  const target = $derived(app.target);
  const tkey = $derived(app.targetKey);

  let dir = $state('');
  let rows = $state.raw<FileEntry[]>([]);
  let total = $state(0);
  let listing = $state(false);
  let error = $state<ContractError | null>(null);
  let query = $state('');
  let searched = $state<string | null>(null);
  let selected = $state<FileEntry | null>(null);
  let preview = $state<AssetPreview | null>(null);
  let previewing = $state(false);
  let previewError = $state<ContractError | null>(null);
  let convert = $state(true);
  // "Open owning record" (7.17).
  const GEOMETRY = /\.(cga|cgf|skin|chr|cdf)$/i;
  let owners = $state<SearchHit[] | null>(null);
  let owning = $state(false);
  $effect(() => {
    void selected?.path;
    owners = null;
  });
  async function findOwners(path: string) {
    if (!target) return;
    owning = true;
    try {
      const hits = await devApi.owner({ target: $state.snapshot(target), path });
      if (hits.length === 1) openOwner(hits[0]!.guid);
      else if (hits.length === 0) toast('info', 'No record names this file', 'Only entity geometry that the explorer indexes has an owner.');
      else owners = hits;
    } catch (e) {
      toast('error', 'Could not look up the owner', toContractError(e).message);
    } finally {
      owning = false;
    }
  }
  const openOwner = (guid: string) => dev.openRecord(guid, () => app.go('explorer'));
  let extracting = $state(false);
  let status = $state<AssetStatus | null>(null);

  async function refreshStatus() {
    if (!target) return;
    try {
      status = await assetApi.status($state.snapshot(target));
    } catch {
      status = null;
    }
  }

  // A folder click or a search drops the answer of the one before it (and a channel switch both).
  const list = guard();
  const prev = guard();
  /** Not open and nothing asked for it: the "Open game data" button. */
  let askOpen = $state(false);

  async function load(d: string, offset = 0) {
    if (!target) return;
    const live = list.next();
    const key = tkey;
    askOpen = false;
    listing = true;
    try {
      const p = await assetApi.list({ target: $state.snapshot(target), dir: d, offset, limit: PAGE });
      if (!live()) return;
      dev.opened.add('files', key);
      dir = p.dir;
      rows = offset ? [...rows, ...p.entries] : p.entries;
      total = p.total;
      searched = null;
      error = null;
      void refreshStatus();
    } catch (e) {
      if (live()) error = toContractError(e);
    } finally {
      if (live()) listing = false;
    }
  }
  /** On mount and channel switch: status only; list the root when the worker is open or was opened this session. */
  async function check() {
    if (!target) return;
    const live = list.next();
    const key = tkey;
    askOpen = false;
    listing = true;
    rows = [];
    total = 0;
    dir = '';
    error = null;
    await refreshStatus();
    if (!live()) return;
    listing = false;
    const plan = openPlan(status?.state, false, dev.opened.has('files', key));
    if (plan === 'ask') askOpen = true;
    else void load('');
  }
  $effect(() => {
    void tkey;
    untrack(() => {
      prev.drop();
      selected = null;
      preview = null;
      previewing = false;
      void check();
    });
  });

  async function search() {
    const q = query.trim();
    if (!q) return void load(dir);
    if (!target) return;
    const live = list.next();
    askOpen = false;
    listing = true;
    try {
      const r = await assetApi.search({ target: $state.snapshot(target), query: q, limit: PAGE });
      if (!live()) return;
      dev.opened.add('files', tkey);
      rows = r.hits;
      total = r.total;
      searched = q;
      error = null;
    } catch (e) {
      if (live()) error = toContractError(e);
    } finally {
      if (live()) listing = false;
    }
  }

  async function select(f: FileEntry) {
    if (f.dir) {
      prev.drop();
      query = '';
      selected = null;
      preview = null;
      previewing = false;
      return void load(f.path);
    }
    selected = f;
    preview = null;
    previewError = null;
    if (!target) return;
    const live = prev.next();
    previewing = true;
    try {
      const p = await assetApi.preview({ target: $state.snapshot(target), path: f.path });
      if (live()) preview = p;
    } catch (e) {
      if (live()) previewError = toContractError(e);
    } finally {
      if (live()) previewing = false;
    }
  }

  const crumbs = $derived(dir ? dir.split('\\').map((name, i, all) => ({ name, path: all.slice(0, i + 1).join('\\') })) : []);
  const parent = $derived(dir.includes('\\') ? dir.slice(0, dir.lastIndexOf('\\')) : dir ? '' : null);

  async function extract(paths: string[], what: string) {
    if (!target || paths.length === 0) return;
    extracting = true;
    try {
      const r = await assetApi.extract({ target: $state.snapshot(target), paths, convert });
      if (r.cancelled) toast('info', 'Extract cancelled', 'Nothing was written.');
      else toast('success', `Extracted ${int(r.files)} files from ${what}`, `${bytesText(r.bytes)} · ${r.path}${r.note ? ` · ${r.note}` : ''}${r.failed.length ? ` · ${r.failed.length} failed` : ''}`);
    } catch (e) {
      const err = toContractError(e);
      if (err.code === 'cancelled') toast('info', 'Extract stopped', 'Files already written stay.');
      else toast('error', 'Extract failed', err.message);
    } finally {
      extracting = false;
    }
  }

  async function close() {
    if (!target) return;
    player.stop();
    dev.opened.forget('files', tkey);
    status = await assetApi.close($state.snapshot(target));
    toast('info', 'Asset browser closed', 'Its memory is returned; it opens again on the next request.');
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Backspace' && parent !== null && !(e.target as HTMLElement).closest('input')) {
      e.preventDefault();
      void load(parent);
    }
  }
  /** A search hit's folder, shown after its name so the name is never the part cut off. */
  const folderOf = (p: string) => (p.includes('\\') ? p.slice(0, p.lastIndexOf('\\')) : '');
  const wemSound = (p: string) => ({ media_id: 0, source: 'external' as const, bank: '', media_path: p });
</script>

<div class="flex h-full min-h-[480px] flex-col gap-3" role="presentation" onkeydown={onKey}>
  <div class="flex flex-wrap items-center gap-2">
    <form
      class="relative min-w-56 flex-1"
      role="search"
      onsubmit={(e) => {
        e.preventDefault();
        void search();
      }}
    >
      <Search class="text-muted-foreground absolute top-1/2 left-2 size-3.5 -translate-y-1/2" aria-hidden="true" />
      <Input class="h-8 pl-7" placeholder="Search paths (every word): javelin diff dds" aria-label="Search the game files" bind:value={query} />
      {#if query}
        <button type="button" class="text-muted-foreground absolute top-1/2 right-2 -translate-y-1/2" aria-label="Clear search" onclick={() => ((query = ''), void load(dir))}><X class="size-3.5" aria-hidden="true" /></button>
      {/if}
    </form>
    <SwitchRow id="files-convert" size="sm" label="Convert when extracting" hint="Textures as PNG (mips merged), CryXML as XML" checked={convert} onchange={(v) => (convert = v)} />
    <Button variant="outline" size="sm" disabled={extracting || !dir || searched !== null} onclick={() => void extract([dir], dir)}><Download aria-hidden="true" /> Extract folder…</Button>
    {#if status?.state === 'ready'}
      <span class="text-muted-foreground text-[11.5px]">{int(status.entries)} files{#if status.memory}{' · '}{bytesText(status.memory)} of memory in use{/if}</span>
      <Button variant="ghost" size="sm" title="Frees the memory it uses; it opens again on the next request" onclick={() => void close()}><Power aria-hidden="true" /> Close game data</Button>
    {/if}
  </div>
  <p class="text-muted-foreground -mt-1 text-[11.5px]">Read only: Data.p4k is never changed, and nothing is written into the game folder. {reminderText(memory.status)} {PERSONAL_USE}</p>
  {#if extracting}<JobProgress job={app.job} />{/if}

  <div class="flex min-h-0 flex-1 gap-3">
    <section class="bg-card @container flex w-[46%] min-w-72 flex-col overflow-hidden rounded-lg border" aria-label="Files">
      <nav class="flex min-h-9 flex-wrap items-center gap-1 border-b px-2 py-1 text-[12px]" aria-label="Folder">
        <Button variant="ghost" size="icon-xs" disabled={parent === null || searched !== null} aria-label="Up one folder" title="Up (Backspace)" onclick={() => parent !== null && void load(parent)}><ArrowUp aria-hidden="true" /></Button>
        {#if searched !== null}
          <span>{int(total)} {total === 1 ? 'match' : 'matches'} for <span class="mono">{searched}</span>{total > rows.length ? ` (first ${rows.length})` : ''}</span>
        {:else}
          {#if crumbs.length}
            <button class="mono focus-visible:ring-ring/60 rounded-sm outline-none hover:underline focus-visible:ring-2" onclick={() => void load('')}>Data.p4k</button>
          {:else}
            <span class="mono font-semibold" aria-current="location">Data.p4k</span>
          {/if}
          {#each crumbs as c, i (c.path)}
            <span class="text-muted-foreground" aria-hidden="true">/</span>
            {#if i === crumbs.length - 1}
              <span class="mono font-semibold" aria-current="location">{c.name}</span>
            {:else}
              <button class="mono focus-visible:ring-ring/60 rounded-sm outline-none hover:underline focus-visible:ring-2" onclick={() => void load(c.path)}>{c.name}</button>
            {/if}
          {/each}
        {/if}
        {#if listing}<LoaderCircle class="text-muted-foreground ml-auto size-3.5 animate-spin motion-reduce:animate-none" aria-hidden="true" />{/if}
      </nav>
      {#if askOpen}
        <div class="grid justify-items-start gap-2 p-4 text-[12.5px]" role="status">
          <p class="font-medium">The game files of {target?.channel ?? 'this channel'} are not open</p>
          <p class="text-muted-foreground text-[12px]">The asset browser reads Data.p4k in a separate process ({OPEN_COST}; it closes after 5 idle minutes).</p>
          <Button size="sm" onclick={() => void load('')}>Open game data</Button>
        </div>
      {:else if error}
        <div class="p-3"><ErrorState title="Could not read the game files" {error} onretry={() => void load(dir)} /></div>
      {:else if !rows.length}
        {#if listing}
          <Empty>Reading…</Empty>
        {:else if searched !== null}
          <Empty>
            No file matches “{searched}”.
            {#snippet action()}<Button variant="outline" size="sm" onclick={() => ((query = ''), void load(dir))}>Clear search</Button>{/snippet}
          </Empty>
        {:else}
          <Empty>This folder is empty.</Empty>
        {/if}
      {:else}
        <VirtualList items={rows} rowHeight={ROW} key={(f) => f.path} resetKey={`${dir}|${searched ?? ''}`} label="Folder contents" class="flex-1 text-[12.5px]">
          {#snippet row(f)}
            <button
              class={cn('hover:bg-accent/60 flex h-full w-full items-center gap-2 px-3 text-left', selected?.path === f.path && 'bg-accent/70')}
              title={f.path}
              onclick={() => void select(f)}
            >
              {#if f.dir}<Folder class="text-primary size-3.5 shrink-0" aria-hidden="true" />{:else}<FileIcon class="text-muted-foreground size-3.5 shrink-0" aria-hidden="true" />{/if}
              {#if searched !== null}
                <!-- The folder gives way first, and in a narrow pane it is left out (the tooltip has the full path). -->
                <span class="mono min-w-0 truncate">{f.name}</span>
                <span class="mono text-muted-foreground hidden min-w-0 flex-auto shrink-[100] truncate text-[11px] @md:inline">{folderOf(f.path)}</span>
              {:else}
                <span class="mono min-w-0 flex-1 truncate">{f.name}</span>
              {/if}
              {#if !f.dir}<span class="text-muted-foreground mono shrink-0 text-[11px]">{bytesText(f.size)}</span>{/if}
            </button>
          {/snippet}
        </VirtualList>
        {#if searched === null && rows.length < total}
          <div class="border-t p-2"><Button variant="outline" size="xs" disabled={listing} onclick={() => void load(dir, rows.length)}>Show {Math.min(PAGE, total - rows.length)} more ({int(total - rows.length)} left)</Button></div>
        {/if}
      {/if}
    </section>

    <section class="bg-card flex min-w-0 flex-1 flex-col overflow-hidden rounded-lg border" aria-label="Preview">
      {#if selected}
        <div class="grid gap-1 border-b px-3 py-2">
          <div class="flex flex-wrap items-center gap-2">
            <h2 class="mono min-w-0 flex-1 truncate text-[13px] font-semibold" title={selected.path}>{selected.name}</h2>
            {#if GEOMETRY.test(selected.name)}
              <Button variant="outline" size="xs" disabled={owning} title="The entity records whose model is this file" onclick={() => selected && void findOwners(selected.path)}><Link aria-hidden="true" /> Open owning record</Button>
            {/if}
            <Button variant="outline" size="xs" disabled={extracting} onclick={() => selected && void extract([selected.path], selected.name)}><Download aria-hidden="true" /> Extract…</Button>
          </div>
          {#if owners}
            <div class="flex flex-wrap items-center gap-1 text-[11.5px]" aria-label="Owning records">
              <span class="text-muted-foreground">{owners.length} records use it:</span>
              {#each owners as o (o.guid)}<Button variant="link" size="xs" class="h-auto p-0" onclick={() => openOwner(o.guid)}>{o.name.replace(/^[^.]*\./, '')}</Button>{/each}
            </div>
          {/if}
          <p class="text-muted-foreground mono truncate text-[11.5px]" title={selected.path}>{selected.path}</p>
          <p class="text-muted-foreground text-[11.5px]">{bytesText(selected.size)} · {bytesText(selected.packed)} in the archive{preview?.width ? ` · ${preview.width} x ${preview.height}` : ''}{preview?.cached ? ' · from the cache' : ''}</p>
        </div>
        <div class="min-h-0 flex-1 overflow-auto p-3 [container-type:size]">
          {#if previewing}
            <p class="text-muted-foreground flex items-center gap-2 text-[12px]"><LoaderCircle class="size-3.5 animate-spin motion-reduce:animate-none" aria-hidden="true" /> Decoding…</p>
          {:else if previewError}
            <ErrorState title="No preview" error={previewError} />
          {:else if preview?.kind === 'image' && preview.image}
            <img src={preview.image} alt={`Texture ${selected.name}`} class="mx-auto block h-auto max-h-[100cqh] w-auto max-w-full min-w-[min(256px,100%)] rounded border object-contain bg-[repeating-conic-gradient(#8884_0_25%,transparent_0_50%)] bg-[length:16px_16px] [image-rendering:pixelated]" />
          {:else if preview?.kind === 'text'}
            <pre class="mono bg-background/60 rounded-md border p-2 text-[11.5px] leading-snug whitespace-pre-wrap">{preview.text}</pre>
            {#if preview.truncated}<p class="text-muted-foreground mt-1 text-[11.5px]">Cut at 1 MB; extract the file for all of it.</p>{/if}
          {:else if preview?.kind === 'audio'}
            {@const s = wemSound(selected.path)}
            <Button variant={player.playing === soundId(s) ? 'default' : 'outline'} size="sm" onclick={() => target && selected && void player.play($state.snapshot(target), s, selected.name)}>
              {#if player.loading === soundId(s)}<LoaderCircle class="animate-spin motion-reduce:animate-none" aria-hidden="true" />{:else if player.playing === soundId(s)}<Square aria-hidden="true" />{:else}<Play aria-hidden="true" />{/if}
              {player.playing === soundId(s) ? 'Stop' : 'Play'}
            </Button>
          {/if}
          {#if preview?.note}<p class="text-muted-foreground mt-2 text-[12px]">{preview.note}</p>{/if}
        </div>
      {:else}
        <Empty>Pick a file to preview it. Folders open with a click; Backspace goes up.</Empty>
      {/if}
    </section>
  </div>
</div>
