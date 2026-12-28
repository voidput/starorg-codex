<script lang="ts">
  /**
   * Export a pack (v2-content-packs.md section 5, decision 3 and the open rights question):
   * the sounds your alerts use, ticked by allowlist into a `.codexpack` with a name, author and
   * licence you type. Your own sounds start ticked; callouts recorded for the bundled voice packs
   * (made with the paid voice plan) start unticked, because whether they may be re-shared is
   * still the owner's call. Sounds you did not make are your responsibility, and the card says
   * so. Your own screens, overlays, looks and panels from the Designer can go in too: always unticked at first, each
   * rebuilt by the same clean-up as sharing one. Nothing else goes in: no handle, path, device name, token or session data.
   */
  import { onMount } from 'svelte';
  import PackageIcon from '@lucide/svelte/icons/package';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Input } from '@/components/ui/input';
  import { Label } from '@/components/ui/label';
  import { toContractError } from '@/lib/contract/client';
  import { packsApi, type PackExportOptions } from '@/lib/contract/packs';
  import { voiceUrlFor } from '@/lib/alertSound';
  import { packDocText } from '@/lib/designer/share';
  import { overlayPanelRefs } from '@/lib/designer/overlayDesigns';
  import { shareDesign, shareOverlay } from '@/lib/designer/packItems';
  import { panelFor } from '@/lib/designer/viewer';
  import { designPanelRefs } from '@/lib/designer/designs';
  import { app } from '@/lib/stores/app.svelte';
  import { buttonsOf } from '@/lib/designer/panel';
  import { designer } from '@/lib/designer/store.svelte';
  import { LICENSES, bytesText, exportedText, exportDefaults, exportKey, exportPicks, exportProblem, toBase64 } from '@/lib/packs';

  const titleCls = 'focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2';
  const uid = $props.id();

  let options = $state<PackExportOptions | null>(null);
  let ticked = $state<Set<string>>(new Set());
  let id = $state('my.sounds');
  let name = $state('');
  let author = $state('');
  let version = $state('1.0.0');
  /** A licence of the list, `other` (typed below) or none. */
  let licenseId = $state('');
  let licenseText = $state('');
  const license = $derived(licenseId === 'other' ? licenseText.trim() : licenseId);
  let about = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let done = $state<string | null>(null);

  let docsTicked = $state<Set<string>>(new Set());
  const sel = 'border-input bg-background h-9 w-full rounded-md border px-2 text-[13px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50 pointer-coarse:h-11';
  /** A screen carries copies of what it uses, from packs too: `from` names those and their licences. */
  const screens = $derived(
    designer.designs.map((d) => {
      const share = shareDesign(d, app.overview?.app_version ?? '', designer.data.panels, designer.data.looks, designer.packItems);
      return {
        key: `mfd|${d.id}`,
        kind: 'mfd' as const,
        name: d.name,
        danger: designPanelRefs(d).some((r) => {
          const p = panelFor(r, designer.panels);
          return !!p && buttonsOf(p).some((b) => b.dangerous);
        }),
        from: share.packs.map((p) => `${p.name} (${p.license ? `licence ${p.license}` : 'no licence given'})`),
        text: () => share.text,
      };
    }),
  );
  const overlays = $derived(
    designer.overlays.map((d) => {
      const share = shareOverlay(d, app.overview?.app_version ?? '', designer.data.panels, designer.data.looks, designer.packItems);
      return {
        key: `overlay|${d.id}`,
        kind: 'overlay' as const,
        name: d.name,
        danger: overlayPanelRefs(d).some((r) => {
          const p = panelFor(r, designer.panels);
          return !!p && buttonsOf(p).some((b) => b.dangerous);
        }),
        from: share.packs.map((p) => `${p.name} (${p.license ? `licence ${p.license}` : 'no licence given'})`),
        text: () => share.text,
      };
    }),
  );
  const docs = $derived([
    ...screens,
    ...overlays,
    ...Object.entries(designer.data.looks).map(([k, l]) => ({ key: `look|${k}`, kind: 'look' as const, name: l.name, danger: false, from: [] as string[], text: () => packDocText('look', l) })),
    ...Object.entries(designer.data.panels).map(([k, p]) => ({ key: `panel|${k}`, kind: 'panel' as const, name: p.panel.name, danger: buttonsOf(p.panel).some((b) => b.dangerous), from: [] as string[], text: () => packDocText('panel', p.panel) })),
  ]);
  const docPicks = $derived(docs.filter((d) => docsTicked.has(d.key)));

  onMount(() => {
    designer.ensure();
    void packsApi
      .exportOptions()
      .then((o) => {
        options = o;
        ticked = exportDefaults(o);
      })
      .catch((e) => (error = toContractError(e).message));
  });

  const problem = $derived(options ? exportProblem(options, ticked, id, name, docPicks.length, version) : null);

  function toggle(key: string, on: boolean) {
    const next = new Set(ticked);
    if (on) next.add(key);
    else next.delete(key);
    ticked = next;
  }

  function toggleDoc(key: string, on: boolean) {
    const next = new Set(docsTicked);
    if (on) next.add(key);
    else next.delete(key);
    docsTicked = next;
  }

  /** A bundled voice line's bytes, from this window's own asset. */
  async function voiceData(pack: string, alert: string): Promise<string | null> {
    const url = voiceUrlFor(pack, alert);
    if (!url) return null;
    const res = await fetch(url);
    return res.ok ? toBase64(await res.arrayBuffer()) : null;
  }

  async function save() {
    if (!options || problem) return;
    busy = true;
    error = null;
    done = null;
    try {
      const sounds = await exportPicks(options, ticked, voiceData);
      const r = await packsApi.export({ id, name, version: version.trim(), author, license, about, sounds, docs: docPicks.map((d) => ({ kind: d.kind, text: d.text() })) });
      if (r) done = `Saved ${r.file_name} (${bytesText(r.bytes)}: ${exportedText(r)}).`;
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      busy = false;
    }
  }
</script>

<Card.Root id="pack-export">
  <Card.Header>
    <Card.Title tabindex={-1} class={titleCls}>Export a pack</Card.Title>
    <Card.Description>Save your own screens, overlays, looks and panels, and the sounds your alerts use, as a .codexpack to share. Only what you tick and type here goes in.</Card.Description>
  </Card.Header>
  <Card.Content class="grid gap-3 text-[13px]">
    {#if !options}
      <p class="text-muted-foreground text-[12.5px]">{error ?? 'Reading your sounds…'}</p>
    {:else if !options.sounds.length && !docs.length}
      <p class="text-muted-foreground text-[12.5px]">No alert uses one of your own sounds or a recorded voice yet. Pick sounds under Live telemetry > Alerts and sounds, or make a screen, look or panel in the Designer first.</p>
    {:else}
      <div class="grid gap-2 sm:grid-cols-2">
        <div class="grid gap-1"><Label for="{uid}-id">Pack id</Label><Input id="{uid}-id" bind:value={id} spellcheck={false} autocomplete="off" /></div>
        <div class="grid gap-1"><Label for="{uid}-name">Name</Label><Input id="{uid}-name" bind:value={name} maxlength={60} /></div>
        <div class="grid gap-1"><Label for="{uid}-author">Author</Label><Input id="{uid}-author" bind:value={author} maxlength={80} /></div>
        <div class="grid gap-1"><Label for="{uid}-version">Version</Label><Input id="{uid}-version" bind:value={version} maxlength={32} spellcheck={false} autocomplete="off" /></div>
        <div class="grid content-start gap-1">
          <Label for="{uid}-license">Licence</Label>
          <select id="{uid}-license" class={sel} bind:value={licenseId}>
            <option value="">None given</option>
            {#each LICENSES as l (l.id)}<option value={l.id}>{l.label}</option>{/each}
            <option value="other">Other…</option>
          </select>
          {#if licenseId === 'other'}<Input aria-label="Other licence" bind:value={licenseText} maxlength={64} placeholder="Its short name" />{/if}
        </div>
        <div class="grid gap-1 sm:col-span-2"><Label for="{uid}-about">About</Label><Input id="{uid}-about" bind:value={about} maxlength={400} /></div>
      </div>
      {#if options.sounds.length}<fieldset class="grid gap-1">
        <legend class="mb-1 font-medium">Sounds</legend>
        {#each options.sounds as s (exportKey(s))}
          <div class="flex items-center gap-2 pointer-coarse:min-h-11">
            <Checkbox id="{uid}-{exportKey(s)}" checked={ticked.has(exportKey(s))} onCheckedChange={(v) => toggle(exportKey(s), v === true)} />
            <Label for="{uid}-{exportKey(s)}" class="font-normal">
              {s.label}: {s.source === 'own' ? s.name : `${s.name} (recorded voice)`}
            </Label>
          </div>
        {/each}
        {#if options.unused_own > 0}
          <p class="text-muted-foreground text-[12px]">{options.unused_own} of your own sounds no alert uses; a pack sound is for an alert, so they are not offered.</p>
        {/if}
      </fieldset>{/if}
      {#if docs.length}
        <fieldset class="grid gap-1">
          <legend class="mb-1 font-medium">Your screens, overlays, looks and panels</legend>
          {#each docs as d (d.key)}
            <div class="flex items-center gap-2 pointer-coarse:min-h-11">
              <Checkbox id="{uid}-{d.key}" checked={docsTicked.has(d.key)} onCheckedChange={(v) => toggleDoc(d.key, v === true)} />
              <Label for="{uid}-{d.key}" class="font-normal">{d.kind === 'look' ? 'Look' : d.kind === 'mfd' ? 'Screen' : d.kind === 'overlay' ? 'Overlay' : 'Panel'}: {d.name}{#if d.danger}<span class="text-warning text-[12px]"> (its dangerous buttons are removed for whoever adds it)</span>{/if}{#if d.from.length}<span class="text-warning text-[12px]"> (carries copies from {d.from.join(', ')}: keeping to their licence is up to you)</span>{/if}</Label>
            </div>
          {/each}
        </fieldset>
      {/if}
      <p class="text-muted-foreground text-[12px]">Recorded voice callouts start unticked: whether they may be shared is not settled yet. Sounds you did not make are your responsibility; the app re-licenses nothing.</p>
      {#if problem}<p class="text-muted-foreground text-[12px]" role="status">{problem}</p>{/if}
      {#if error}<p role="alert" class="text-destructive text-[12.5px]">{error}</p>{/if}
      {#if done}<p role="status" class="text-success text-[12.5px]">{done}</p>{/if}
      <div><Button variant="outline" size="sm" class="pointer-coarse:h-11" disabled={busy || !!problem} onclick={() => void save()}><PackageIcon aria-hidden="true" /> Export pack…</Button></div>
    {/if}
  </Card.Content>
</Card.Root>
