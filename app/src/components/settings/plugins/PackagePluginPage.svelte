<script lang="ts">
  /**
   * A sandboxed plugin's own page (docs/plans/specs/plugin-sandbox.md, section 13): its state and
   * what to do about it, updates, its sign-in, options, what it may read of the game's log, what
   * it saved, what it may do, and Uninstall. All of it is there while the plugin is off too: what
   * stops it, and taking it away, never depend on its switch. The words are the app's own; of the
   * package only its id and the labels of its links and buttons are shown, those in PluginLinks.svelte.
   */
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Label } from '@/components/ui/label';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import PackageNotices from './PackageNotices.svelte';
  import PluginLinks from './PluginLinks.svelte';
  import PluginOptions from './PluginOptions.svelte';
  import PluginSection from './PluginSection.svelte';
  import SavedDialog from './SavedDialog.svelte';
  import { pluginsApi, type PluginInfo, type PluginLogPick, type PluginSavedAnswer } from '@/lib/contract/plugins';
  import { fmtDateTime, fmtSize } from '@/lib/format';
  import { LOG_WORDS, addressToSave, asksAddress, connectHint, dataText, givenTexts, limitChoices, logLevels, needsUser, originText, privateOf, signInText, stateHelp, warnings } from '@/lib/pluginPackages';
  import { isPrivateSlot, optionsSummary, pluginAnchor, sentence } from '@/lib/plugins';
  import { openLink } from '@/lib/links';
  import { revealSetting } from '@/lib/settingsNav.svelte';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let { p }: { p: PluginInfo } = $props();

  const k = $derived(p.package!);
  const i = $derived(k.installed);
  const own = $derived(isPrivateSlot(p));
  const mine = $derived(privateOf(pluginPackages.keys, p.id));
  const help = $derived(stateHelp(k.state));
  /** The notice above it says it, with the button. */
  const noticed = $derived((help?.action === 'repair' && !!plugins.list?.packages?.stop_list_damaged) || (help?.action === 'remove_all' && !!plugins.list?.packages?.list_unreadable));
  const warn = $derived(i ? warnings(i) : []);
  const busy = $derived(pluginPackages.busy.has(p.id));
  const error = $derived(pluginPackages.errorOf(p.id));
  const signsIn = $derived(k.signed_in || !!i?.grants.includes('sign_in'));
  const hint = $derived(connectHint({ enabled: p.enabled, running: p.enabled && k.state === 'ready' && p.state.state === 'running', needs_address: k.needs_address }));
  const asks = $derived(asksAddress(i));
  /** What was typed into the address field; null: it shows the one that is kept. */
  let typed = $state<string | null>(null);
  const toSave = $derived(addressToSave(typed ?? '', mine.address));
  const from_file = $derived(!!plugins.list?.packages?.from_file);
  const may = $derived(i ? givenTexts(i, fmtSize) : []);

  /** A change from this page; the refusal shows at the top of it. */
  const change = (ask: () => ReturnType<typeof pluginsApi.list>, no?: string) => pluginPackages.run(p.id, ask, no);

  const waiting = $derived(k.sign_in_phase === 'waiting');
  const signIn = $derived(signInText(k.sign_in_phase, k.signed_in));
  // What it saved grows without a new list: read once for every page that opens.
  const id = $derived(p.id);
  $effect(() => {
    void id;
    typed = null;
    void plugins.load();
  });
  // The one end of a sign-in that comes without a new list is its time running out.
  $effect(() => {
    if (!waiting) return;
    const t = setInterval(() => void plugins.load(), 30_000);
    return () => clearInterval(t);
  });
  const connect = () => change(() => pluginsApi.signIn(p.id));
  async function saveAddress(address: string | null) {
    if ((await change(() => pluginsApi.setAddress(p.id, address))) !== 'done') return;
    // The field shows what was kept, which is read with the keys.
    await pluginPackages.load();
    typed = null;
    toast('success', address ? 'The address is saved' : 'The address is removed');
  }
  const disconnect = () => change(() => pluginsApi.signOut(p.id));

  let askUninstall = $state(false);
  let askData = $state(false);
  let askEmpty = $state(false);
  /** The question names what it saved, as it is now. */
  async function openUninstall() {
    await plugins.load();
    askUninstall = true;
  }
  async function uninstall(saved: PluginSavedAnswer) {
    // Its row may be gone with the answer.
    const [name, had, back] = [p.name, !!i?.saved_bytes, own ? 'private-plugins' : 'plugins'];
    const ran = await change(() => pluginsApi.uninstall(p.id, saved));
    if (ran === 'done') {
      toast('success', `${name} is uninstalled`, saved === 'keep' && had ? 'What it saved is kept.' : null);
      if (!(await revealSetting('addons', back))) await revealSetting('addons', 'plugins');
    }
    return ran;
  }
  /** For the dialogs that stay open with the reason. */
  async function orThrow(ask: () => ReturnType<typeof pluginsApi.list>) {
    if ((await change(ask)) === 'failed') throw new Error(pluginPackages.errorOf(p.id) ?? 'It did not work.');
  }
</script>

{#snippet act(action: NonNullable<ReturnType<typeof stateHelp>>['action'])}
  {#if action === 'keys'}
    <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={() => void revealSetting('addons', 'private-plugins')}>Open plugins from a file <ArrowRight aria-hidden="true" /></Button>
  {:else if (action === 'file' || (action === 'update' && i?.origin !== 'index')) && from_file}
    <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void pluginPackages.fromFile(p.id)}>Install from a file…</Button>
  {:else if action === 'update' && !i?.update}
    <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void pluginPackages.fromIndex(p.id)}>Look for an update</Button>
  {/if}
  {#if k.state === 'blocked_by_starorg'}<Button size="sm" variant="link" class="px-0 pointer-coarse:min-h-11" onclick={() => void openLink('plugin-blocks')}>Why StarOrg stops a plugin <ExternalLink aria-hidden="true" /></Button>{/if}
{/snippet}

<div class="grid gap-2" data-package={k.state}>
  {#if error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}
  <PackageNotices />
  {#if help && i && !noticed}
    <div class={['grid gap-2 rounded-lg border px-3 py-2.5', needsUser(k.state) && 'border-warning/40 bg-warning/10']} role="status" data-package-state={k.state}>
      <p class="flex items-start gap-2 text-[13px] font-medium">
        {#if needsUser(k.state)}<TriangleAlert class="text-warning mt-0.5 size-4 shrink-0" aria-hidden="true" />{/if}
        {k.text ? sentence(k.text) : 'It does not run now.'}
      </p>
      <p class="max-w-[90ch] text-[12.5px]">{help.text}</p>
      <div class="flex flex-wrap gap-2 empty:hidden">{@render act(help.action)}</div>
    </div>
  {/if}
  {#each warn as w (w)}
    <p class="border-warning/40 bg-warning/10 flex items-start gap-2 rounded-lg border px-3 py-2.5 text-[12.5px]"><TriangleAlert class="text-warning mt-0.5 size-4 shrink-0" aria-hidden="true" /> {w}</p>
  {/each}

  {#if !i}
    <div class="grid gap-2 rounded-lg border px-3 py-2.5 text-[12.5px]">
      {#if k.state !== 'not_installed' && !noticed}<p class="text-warning" role="status">{sentence(k.text)}</p>{/if}
      <p>{own ? 'Nothing is installed here.' : 'It is not installed.'}{k.signed_in ? ' A sign-in of it is still kept.' : ''}</p>
      <div class="flex flex-wrap gap-2">
        {#if own}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={() => void revealSetting('addons', 'private-plugins')}>Open private plugins <ArrowRight aria-hidden="true" /></Button>
        {:else if k.state === 'not_installed'}<Button size="sm" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void pluginPackages.fromIndex(p.id)}>{busy ? 'Reading the official list…' : 'Install…'}</Button>
          {#if from_file}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void pluginPackages.fromFile(p.id)}>Install from a file…</Button>{/if}{/if}
        {#if k.signed_in}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void disconnect()}>Disconnect</Button>{/if}
        {#if k.state === 'blocked_by_starorg'}{@render act(null)}{/if}
      </div>
    </div>
  {:else}
    {#if i.update}
      <div class="flex flex-wrap items-center gap-x-3 gap-y-2 rounded-lg border px-3 py-2.5">
        <p class="text-[13px]">Version {i.update} is available. You have {i.version}.</p>
        <Button size="sm" class="ml-auto pointer-coarse:min-h-11" disabled={busy} onclick={() => void pluginPackages.fromIndex(p.id)}>{busy ? 'Reading…' : 'Review the update…'}</Button>
      </div>
    {/if}

    {#if signsIn}
      <PluginSection title="Sign-in" summary={k.signed_in ? 'Signed in' : 'Not signed in'} open>
        <div class="flex flex-wrap items-center gap-2" role="status"><ToneBadge tone={k.signed_in ? 'success' : 'muted'} label={k.signed_in ? 'Signed in' : 'Not signed in'} />
          {#if signIn}<span class="text-[12.5px]" data-sign-in={k.sign_in_phase}>{signIn}</span>{/if}</div>
        {#if asks}
          <form class="grid max-w-xl gap-1" aria-label="Server of this plugin" data-address={k.needs_address ? 'missing' : 'set'} onsubmit={(e) => { e.preventDefault(); if (toSave) void saveAddress(toSave); }}>
            <Label for="{pluginAnchor(p.id)}-address">Address of your server</Label>
            <div class="flex flex-wrap items-center gap-2">
              <Input id="{pluginAnchor(p.id)}-address" class="min-w-0 flex-1 basis-60 pointer-coarse:min-h-11" bind:value={() => typed ?? mine.address ?? '', (v) => (typed = v ?? '')} disabled={busy} autocomplete="off" autocapitalize="off" spellcheck={false} placeholder="https://codex.example.org" aria-describedby="{pluginAnchor(p.id)}-address-help" />
              <Button type="submit" size="sm" class="pointer-coarse:min-h-11" disabled={busy || !toSave}>Save</Button>
              {#if !k.needs_address}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void saveAddress(null)}>Remove</Button>{/if}
            </div>
            <p id="{pluginAnchor(p.id)}-address-help" class="text-muted-foreground max-w-[90ch] text-[12px]">Paste a link to it: only the name of the server is kept. Whoever runs that server can read what this plugin sends, so enter only one you trust. Another address, or none, signs you out and restarts the plugin.</p>
          </form>
        {/if}
        <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">
          {k.signed_in ? "The sign-in is kept in your system's password store. Disconnect deletes it from this PC; to end it at the other side too, do that there." : asks ? 'Connect opens your browser at the address of your server.' : 'Connect opens your browser at the address the plugin named when you installed it.'}
        </p>
        <div class="flex flex-wrap items-center gap-2">
          {#if i.grants.includes('sign_in')}<Button size="sm" variant={k.signed_in ? 'outline' : 'default'} class="pointer-coarse:min-h-11" disabled={busy || !!hint} onclick={() => void connect()}>{k.signed_in ? 'Sign in again…' : 'Connect…'}</Button>{/if}
          {#if k.signed_in}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void disconnect()}>Disconnect</Button>{/if}
          {#if hint && i.grants.includes('sign_in')}<span class="text-muted-foreground text-[12px]" data-connect-hint>{hint}</span>{/if}
        </div>
      </PluginSection>
    {/if}

    {#if Array.isArray(p.options) && p.options.length}
      <PluginSection title="Options" summary={optionsSummary(p.options)} open>
        <PluginOptions {p} />
        {#if p.enabled}<p class="text-muted-foreground text-[12px]">A change here restarts the plugin.</p>{/if}
      </PluginSection>
    {/if}

    {#if i.grants.includes('links') || i.grants.includes('opens')}<PluginLinks id={p.id} ownId={own ? mine.own_id : p.id} version="{i.sha256} {k.state}" />{/if}

    {#if i.log}
      {@const levels = logLevels(i.log.asked)}
      <PluginSection title="Game log" summary={LOG_WORDS[i.log.now]}>
        <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
          <label class="text-[13px] font-medium" for="{pluginAnchor(p.id)}-log">It may read</label>
          <SelectField id="{pluginAnchor(p.id)}-log" ariaLabel="What it may read of the game's log" options={levels.map((l) => ({ id: l, label: LOG_WORDS[l] }))} value={i.log.now} disabled={busy} onchange={(v: PluginLogPick) => void change(() => pluginsApi.setLog(p.id, v))} />
        </div>
        <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">It cannot get more than it asked for: {LOG_WORDS[i.log.asked].toLowerCase()}. Your system asks before you give it more. What it already saved stays when you give it less.</p>
      </PluginSection>
    {/if}

    <PluginSection title="Saved on this PC" summary={i.saved_bytes ? fmtSize(i.saved_bytes) : 'Nothing'} attention={!!i.data && (i.data.state === 'damaged' || i.data.state === 'newer' || i.data.state === 'unreadable')}>
      <p class="text-[13px]">{i.saved_bytes ? `It has saved ${fmtSize(i.saved_bytes)}.` : 'It has saved nothing.'}</p>
      {#if i.data}
        {@const d = i.data}
        {@const note = dataText(d)}
        {#if note}<p class={['max-w-[90ch] text-[12.5px]', d.state === 'new' ? 'text-muted-foreground' : 'text-warning']}>{note}</p>{/if}
        {#if d.asked}
          <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
            <div class="grid gap-0.5">
              <label class="text-[13px] font-medium" for="{pluginAnchor(p.id)}-limit">Most its database may take</label>
              <p class="text-muted-foreground text-[12px]">It uses {fmtSize(d.used)} and would like up to {fmtSize(d.asked)}.</p>
            </div>
            <SelectField id="{pluginAnchor(p.id)}-limit" ariaLabel="Most its database may take" options={limitChoices(d).map((n) => ({ id: String(n), label: fmtSize(n) }))} value={String(d.limit)} disabled={busy} onchange={(v) => void change(() => pluginsApi.setDataLimit(p.id, Number(v)))} />
          </div>
        {/if}
        <div class="flex flex-wrap gap-2">
          {#if d.state === 'damaged' || d.state === 'unreadable'}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => (askEmpty = true)}>Start with an empty database…</Button>{/if}
          {#if d.used > 0 || d.state === 'newer'}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => (askData = true)}>Delete its database…</Button>{/if}
        </div>
      {/if}
    </PluginSection>

    <PluginSection title="What it may do" summary="Version {i.version} · {originText(i)}">
      <div class="text-muted-foreground grid gap-1.5 text-[12px]">
        {#if may.length}
          <p>While its switch is on, it may:</p>
          <ul class="list-disc pl-4" data-given>{#each may as t (t)}<li class="break-words">{t}</li>{/each}</ul>
        {:else}<p>It was given nothing.</p>{/if}
        {#if asks || i.grants.some((g) => g.startsWith('net:'))}<p>It sent {fmtSize(k.sent_today)} today, of at most {fmtSize(k.sent_per_day)} a day (UTC).</p>{/if}
        <dl class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-0.5">
          <dt>Version</dt><dd>{i.version}, installed {fmtDateTime(i.installed_at)}</dd>
          <dt>From</dt><dd>{originText(i)}</dd>
          {#if own && mine.own_id}<dt>Its own id</dt><dd class="mono break-all">{mine.own_id}</dd>{/if}
          <dt>Signed with</dt><dd class="break-words">{#if mine.label}{mine.label} ·{' '}{/if}<span class="mono">{i.key_id}</span></dd>
          <dt>File</dt><dd class="mono break-all">{i.sha256}</dd>
        </dl>
      </div>
    </PluginSection>

    <div class="flex flex-wrap items-center gap-2 pt-1">
      {#if from_file && i.origin !== 'index'}<Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void pluginPackages.fromFile(p.id)}>Update from a file…</Button>{/if}
      <Button size="sm" variant="destructive" class="pointer-coarse:min-h-11" disabled={busy} onclick={() => void openUninstall()}>Uninstall…</Button>
    </div>
  {/if}
</div>

{#if i}
  <SavedDialog
    bind:open={askUninstall}
    title="Uninstall {pluginPackages.named(p)}?"
    description="It stops, and its files, its permissions and its sign-in are deleted from this PC.{i.saved_bytes ? ` It has saved ${fmtSize(i.saved_bytes)}.` : ''}"
    confirmLabel="Uninstall"
    ask={i.saved_bytes > 0}
    {error}
    onconfirm={uninstall}
  />
  <ActionDialog bind:open={askData} title="Delete the database of {pluginPackages.named(p)}?" description="Everything in it is gone for good. The plugin stays installed and starts with an empty one." confirmLabel="Delete" busyLabel="Deleting…" destructive onconfirm={() => orThrow(() => pluginsApi.deleteData(p.id))} />
  <ActionDialog bind:open={askEmpty} title="Start with an empty database?" description="{pluginPackages.named(p)} begins again from nothing. The file that does not read is kept beside the new one, until you delete its data." confirmLabel="Start empty" destructive onconfirm={() => orThrow(() => pluginsApi.startEmpty(p.id))} />
{/if}
