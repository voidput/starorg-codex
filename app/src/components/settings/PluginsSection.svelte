<script lang="ts">
  /**
   * Settings > Add-ons > Plugins (docs/plans/specs/v2-plugin-host.md, section 10): one row per
   * plugin in start order, with its state as words, its switch, what it needs and what uses
   * it, a link to its own settings and, behind Details, its id, tier, version and what it may
   * do. Live telemetry and the bridge keep their own sections; a row links to them and copies
   * nothing. The relay's row (RelayPluginRow.svelte) and the local MCP server's row
   * (McpPluginRow.svelte, anchor `mcp-server`) hold their own controls. Hidden when there is no
   * plugin and no error.
   *
   * The two confirms: switching off a provider that others need (the host answers
   * `needs_confirm`), and switching on a plugin whose provider is off (its switch is saved,
   * then this offers the provider's setup). A state change moves no focus. "Show activity"
   * opens the audit list (ids and counts only).
   */
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import * as Card from '@/components/ui/card';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { Switch } from '@/components/ui/switch';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import RelayPluginRow from '@/components/settings/RelayPluginRow.svelte';
  import McpPluginRow from '@/components/settings/McpPluginRow.svelte';
  import MemoryWarningDialog from '@/components/settings/MemoryWarningDialog.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';
  import { getTransport, toContractError } from '@/lib/contract/client';
  import { pluginsApi, type PluginAudit, type PluginInfo, type PluginList, type PluginRef } from '@/lib/contract/plugins';
  import { auditKindText, cardShown, chipOf, grantText, holdsText, MCP_PLUGIN, offProvider, ownRow, pauseConfirm, providerConfirm, refsText, RELAY_PLUGIN, SESSION_ONLY_TEXT, stateLine, type ConfirmText } from '@/lib/plugins';
  import { setupBlock } from '@/lib/relay';
  import { startConfirm } from '@/lib/relayplugin';
  import { relay } from '@/lib/stores/relay.svelte';
  import { revealSetting } from '@/lib/settingsNav.svelte';
  import { SETTINGS_CATEGORIES } from '@/lib/settings';

  let list = $state<PluginList | null>(null);
  /** Plugins whose switch or retry is on its way: two rows can wait at once. */
  const busy = new SvelteSet<string>();
  let error = $state<string | null>(null);
  let details = $state<Record<string, boolean>>({});
  let activityOpen = $state(false);
  let audit = $state<PluginAudit | null>(null);
  /** The open confirm: what it says and what its button does. */
  let confirm = $state<{ text: ConfirmText; run: () => Promise<void> } | null>(null);
  let confirmBusy = $state(false);
  /** The open confirm is the relay's. */
  let relayAsked = false;
  /** The MCP server's row asks the memory question before it starts (addendum 7.18). */
  let mcpAsk = $state<PluginInfo | null>(null);

  async function load() {
    try {
      list = await pluginsApi.list();
    } catch (e) {
      error = toContractError(e).message;
    }
  }

  onMount(() => {
    void load();
    let stop: (() => void) | null = null;
    let gone = false;
    void getTransport()
      .then((t) =>
        t.onPlugins((l) => {
          list = l;
          if (activityOpen) void loadAudit();
        }),
      )
      .then((off) => (gone ? off() : (stop = off)));
    return () => {
      gone = true;
      stop?.();
    };
  });

  /** The Settings section behind an anchor. */
  function open(anchor: string) {
    const cat = SETTINGS_CATEGORIES.find((c) => c.children.some((ch) => ch.anchor === anchor))?.id ?? 'advanced';
    void revealSetting(cat, anchor);
  }

  /** The relay sends data off this PC: what is missing opens its setup, else it asks first. */
  async function askRelay(p: PluginInfo) {
    const s = await relay.load(true);
    if (!s || setupBlock(s.blocked_by)) relay.openWizard('missing');
    else {
      relayAsked = true;
      confirm = { text: startConfirm(s), run: () => set(p, true, true) };
    }
  }

  /** `ok`: the pause confirm was answered; `asked`: the start question was. */
  async function set(p: PluginInfo, on: boolean, ok = false, asked = false) {
    if (on && !asked && p.id === MCP_PLUGIN) {
      mcpAsk = p;
      return;
    }
    busy.add(p.id);
    error = null;
    try {
      if (on && !ok && p.id === RELAY_PLUGIN) return await askRelay(p);
      const r = await pluginsApi.setEnabled(p.id, on, ok);
      list = r.list;
      if (r.outcome === 'needs_confirm') {
        const pauses: PluginRef[] = r.pauses;
        confirm = { text: pauseConfirm(p, pauses), run: () => set(p, false, true) };
      } else if (r.outcome === 'needs_setup' && r.setup) {
        if (p.id === RELAY_PLUGIN) relay.openWizard('missing');
        else open(r.setup);
      } else if (r.outcome === 'refused') {
        error = r.message;
      } else if (on) {
        const now = r.list.plugins.find((x) => x.id === p.id);
        const provider = now ? offProvider(now, r.list) : null;
        if (now && provider) confirm = { text: providerConfirm(now, provider), run: async () => (provider.setup ? open(provider.setup) : undefined) };
      }
    } catch (e) {
      const why = toContractError(e).message;
      await load();
      error = why;
    } finally {
      busy.delete(p.id);
    }
  }

  async function retry(p: PluginInfo) {
    busy.add(p.id);
    try {
      list = await pluginsApi.retry(p.id);
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      busy.delete(p.id);
    }
  }

  async function runConfirm() {
    const c = confirm;
    if (!c) return;
    confirmBusy = true;
    try {
      await c.run();
      // A run may ask the next question (the relay started with Live telemetry off).
      if (confirm === c) confirm = null;
    } finally {
      confirmBusy = false;
    }
  }

  async function loadAudit() {
    try {
      audit = await pluginsApi.audit();
    } catch {
      audit = null;
    }
  }

  // The audit list is read when it is opened (and again with each list change while open).
  $effect(() => {
    if (activityOpen) void loadAudit();
  });

  const titleCls = 'focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2';
  const rows = $derived(Array.isArray(list?.plugins) ? list.plugins : []);
</script>

{#if cardShown(list) || error}
  <Card.Root id="plugins">
    <Card.Header>
      <Card.Title tabindex={-1} class={titleCls}>Plugins</Card.Title>
      <Card.Description>What runs inside the app. Each switch is the same one as in the plugin's own settings.</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-3">
      {#if list?.error}
        <p class="text-destructive text-[12px]" role="alert">Plugins are off: {list.error}</p>
      {:else}
        <ul class="grid gap-2" aria-label="Plugins">
          {#each rows as p (p.id)}
            {@const chip = chipOf(p)}
            {@const line = list ? stateLine(p, list) : null}
            {@const needs = refsText('Needs', p.requires)}
            {@const usedBy = refsText('Used by', p.used_by)}
            {@const holds = list ? holdsText(p, list) : null}
            <li id={ownRow(p.id) ?? undefined} class="grid scroll-mt-4 gap-1.5 rounded-md border px-3 py-2.5" data-plugin={p.id}>
              <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
                <label class="flex min-h-11 items-center gap-2.5" for="plugin-{p.id}">
                  <Switch
                    id="plugin-{p.id}"
                    bind:checked={() => p.enabled || mcpAsk?.id === p.id, (v) => void set(p, v)}
                    disabled={p.state.state === 'unavailable' || busy.has(p.id)}
                    aria-describedby="plugin-{p.id}-state"
                  />
                  <span class="font-medium">{p.name}</span>
                </label>
                {#if p.experimental}<span class="text-muted-foreground rounded border px-1.5 text-[11px]">Experimental</span>{/if}
                <ToneBadge tone={chip.tone} label={chip.label} class="ml-auto" />
              </div>
              <p class="text-muted-foreground text-[12px]">{p.description}</p>
              <div id="plugin-{p.id}-state" class="grid gap-0.5 text-[12px]">
                {#if line?.text}<p>{line.text}</p>{/if}
                {#if p.session_only}<p class="text-muted-foreground">{SESSION_ONLY_TEXT}</p>{/if}
              </div>
              {#if p.id === RELAY_PLUGIN && p.state.state !== 'unavailable'}
                <RelayPluginRow stamp={JSON.stringify([p.enabled, p.state])} hidden={p.state.state === 'waiting' && p.state.cause.kind === 'provider'} busy={busy.has(p.id)} onswitch={(on) => void set(p, on)} />
              {/if}
              {#if p.id === MCP_PLUGIN && p.state.state !== 'unavailable'}
                <McpPluginRow stamp={JSON.stringify([p.enabled, p.state])} />
              {/if}
              {#if (line?.link && line.link.anchor !== p.setup) || line?.retry || (line?.link && p.id !== RELAY_PLUGIN)}
                <div class="flex flex-wrap gap-2">
                  {#if line.retry}<Button size="sm" variant="outline" class="min-h-11" disabled={busy.has(p.id)} onclick={() => void retry(p)}>Try again</Button>{/if}
                  {#if line.link}{@const l = line.link}<Button size="sm" variant="link" class="min-h-11 px-0" onclick={() => open(l.anchor)}>{l.label}</Button>{/if}
                </div>
              {/if}
              {#if needs || usedBy}
                <p class="text-muted-foreground text-[12px]">{[needs, usedBy].filter(Boolean).join(' · ')}</p>
              {/if}
              <div class="flex flex-wrap items-center gap-3">
                {#if p.setup && p.id !== RELAY_PLUGIN && p.setup !== ownRow(p.id)}{@const s = p.setup}<Button size="sm" variant="link" class="min-h-11 px-0" onclick={() => open(s)}>Settings</Button>{/if}
                <DetailsToggle controls="plugin-{p.id}-details" class="min-h-11" bind:open={() => details[p.id] ?? false, (v) => (details[p.id] = v)} />
              </div>
              <DetailsPanel id="plugin-{p.id}-details" open={details[p.id] ?? false}>
                <p>Id <span class="mono">{p.id}</span> · {p.tier} · version {p.version}</p>
                {#if holds}<p>{holds}</p>{/if}
                {#if p.grants.length}
                  <p>While its switch is on, it may:</p>
                  <ul class="list-disc pl-4">
                    {#each p.grants as g (g.capability + g.scope)}<li>{grantText(g)}</li>{/each}
                  </ul>
                {:else}
                  <p>Nothing is granted while its switch is off.</p>
                {/if}
              </DetailsPanel>
            </li>
          {/each}
        </ul>
      {/if}
      {#if error}<p class="text-destructive text-[12px]" role="alert">{error}</p>{/if}
      <DetailsToggle controls="plugins-activity" label="Show activity" class="min-h-11" bind:open={activityOpen} />
      <DetailsPanel id="plugins-activity" open={activityOpen}>
        {#if audit && audit.entries.length}
          <table class="w-full text-left text-[12px]">
            <caption class="sr-only">Plugin activity in this run of the app, oldest first</caption>
            <thead><tr><th scope="col">Time (UTC)</th><th scope="col">Plugin</th><th scope="col">What happened</th><th scope="col">Count</th></tr></thead>
            <tbody>
              {#each audit.entries as e, i (i)}
                <tr><td class="mono">{e.at}</td><td class="mono">{e.plugin}</td><td>{auditKindText(e.kind)} <span class="mono">{e.what}</span></td><td>{e.count}</td></tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <p>Nothing yet in this run of the app.</p>
        {/if}
      </DetailsPanel>
    </Card.Content>
  </Card.Root>
{/if}

<MemoryWarningDialog
  bind:open={() => mcpAsk !== null, (v) => { if (!v) mcpAsk = null; }}
  what="mcp"
  onconfirm={async () => {
    const p = mcpAsk;
    if (p) await set(p, true, false, true);
  }}
/>

<Dialog.Root open={confirm !== null} onOpenChange={(v) => { if (!v && !confirmBusy) confirm = null; }}>
  <Dialog.Content
    class="sm:max-w-lg"
    showCloseButton={!confirmBusy}
    onCloseAutoFocus={(e: Event) => {
      // Start sharing took the button that opened this away: the row's switch has the focus.
      if (!relayAsked) return;
      relayAsked = false;
      e.preventDefault();
      document.getElementById(`plugin-${RELAY_PLUGIN}`)?.focus();
    }}
  >
    {#if confirm}
      <Dialog.Header>
        <Dialog.Title>{confirm.text.title}</Dialog.Title>
        <Dialog.Description>
          {#each confirm.text.lines as l (l)}<span class="block">{l}</span>{/each}
        </Dialog.Description>
      </Dialog.Header>
      <Dialog.Footer>
        <Button variant="outline" class="min-h-11" disabled={confirmBusy} onclick={() => (confirm = null)}>{confirm.text.confirm.startsWith('Open') ? 'Not now' : 'Cancel'}</Button>
        <Button class="min-h-11" disabled={confirmBusy} onclick={() => void runConfirm()}>{confirm.text.confirm}</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
