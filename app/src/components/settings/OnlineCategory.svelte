<script lang="ts">
  /**
   * Settings > Online and privacy: how many connections are on (the app has no telemetry), the
   * Downloads card (updates, text fixes, UEX prices, StarOrg Tools, and with Developer mode the
   * published LIVE builds for Diff) and the StarOrg Tools card. The Dumper's Repo upload is a
   * plugin since 2.1: it still counts among the connections, and its old place is one line to
   * its page under Add-ons.
   */
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import * as Card from '@/components/ui/card';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import UpdatesSection from '@/components/settings/UpdatesSection.svelte';
  import PatchReposSection from '@/components/settings/PatchReposSection.svelte';
  import UexSection from '@/components/settings/UexSection.svelte';
  import PluginPointer from '@/components/settings/plugins/PluginPointer.svelte';
  import { DUMPERS_PLUGIN } from '@/lib/plugins';
  import StarOrgCard from '@/components/settings/StarOrgCard.svelte';
  import HiddenDevNote from '@/components/settings/HiddenDevNote.svelte';
  import DevBadge from '@/components/settings/DevBadge.svelte';
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';
  import { onMount } from 'svelte';
  import { downloadRows } from '@/lib/settings';
  import { relaySendsTo } from '@/lib/relay';
  import { relay } from '@/lib/stores/relay.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { patchSettings } from '@/lib/settingsNav.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { updates } from '@/lib/stores/update.svelte';
  import { storeManaged } from '@/lib/update';

  let privacy = $state(false);
  const rows = $derived(app.settings ? downloadRows(app.settings, { storeManaged: storeManaged(updates.status) }) : []);
  const on = $derived(rows.filter((r) => r.on).length);
  /** Relay sharing is not a download switch, but it sends data while on: say so here. */
  const relayHost = $derived(relaySendsTo(relay.status));
  /** What goes out besides downloads: the relay while sharing, owned blueprints to Dumper's Repo, paired devices while LAN view listens. */
  const sends = $derived(
    [relayHost ? `Relay sharing is also on: the live data you chose under Live telemetry > Relay settings goes to ${relayHost}.` : '', app.settings?.network.dumpers ? "The Dumper's Repo plugin is on: with your key saved, the blueprints you own go to your account there." : '', lan.sharing ? 'LAN view is on: paired devices on your network can view the live data.' : ''].filter(Boolean).join(' '),
  );
  onMount(() => {
    if (!relay.status) void relay.load(true);
    return lan.watch();
  });
</script>

{#if app.settings}
  {@const s = app.settings}
  {@const dev = s.advanced.developer_mode}
  <div class="border-success/35 bg-card grid gap-2 rounded-lg border px-4 py-3">
    <p class="flex flex-wrap items-center gap-x-2 gap-y-1">
      <ShieldCheck class="text-success size-4 shrink-0" aria-hidden="true" />
      <b class="font-semibold">{on} of {rows.length} connections on.</b>
      <span>{sends ? `${sends} ` : ''}Nothing else leaves this PC: the app has no telemetry, crash upload or analytics.</span>
      <DetailsToggle controls="privacy-details" bind:open={privacy} />
    </p>
    <DetailsPanel id="privacy-details" open={privacy}>
      <p>"Download prebuilt game data" is under Game. With it and everything below off, the app itself makes no network request.</p>
      <p>On Windows the window is drawn by Microsoft's WebView2 runtime, which has its own update traffic that the app cannot fully switch off. On Linux the window loads only the app's own pages.</p>
    </DetailsPanel>
  </div>

  <Card.Root id="network">
    <Card.Header>
      <Card.Title tabindex={-1} class="focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2">Downloads</Card.Title>
    </Card.Header>
    <Card.Content class="grid gap-2">
      <UpdatesSection checked={s.network.check_updates} onchange={(v) => patchSettings((x) => (x.network.check_updates = v))} />
      <PatchReposSection checked={s.patch_repos?.download ?? true} onchange={(v) => patchSettings((x) => (x.patch_repos = { ...x.patch_repos, download: v }))} />
      <UexSection checked={s.network.uex} onchange={(v) => patchSettings((x) => (x.network.uex = v))} />
      <div id="net-dumpers" class="scroll-mt-4 grid gap-0.5 py-1" data-setting-row>
        <p class="text-[13px]">Upload blueprints to Dumper's Repo <span class="text-muted-foreground text-[12px]">({s.network.dumpers ? 'on' : 'off'})</span></p>
        <PluginPointer plugin={DUMPERS_PLUGIN} name="Dumper's Repo" />
      </div>
      <SwitchRow
        id="net-starorg"
        label="Connect StarOrg Tools"
        hint="Lets you sign in to starorg.tools to sync blueprints and your hangar."
        checked={s.network.starorg}
        onchange={(v) => patchSettings((x) => (x.network.starorg = v))}
      >
        {#snippet details()}
          <p>Sign-in happens in your browser. Nothing is sent until you sign in, and then only what you turn on under What to sync below. The token is kept on this computer only.</p>
        {/snippet}
      </SwitchRow>
      {#if dev || s.network.published_dumps}
        <SwitchRow
          id="net-dumps"
          label="Download published LIVE builds for Diff"
          hint="Lets Diff compare old and new LIVE builds without having them installed."
          checked={s.network.published_dumps}
          onchange={(v) => patchSettings((x) => (x.network.published_dumps = v))}
        >
          {#snippet badge()}<DevBadge />{/snippet}
          {#snippet details()}
            <p>Downloads the data of past LIVE builds from github.com/voidput/sc-gamedata-dumps. Checked by checksum, read as data only. Applying always reads Data.p4k on this computer.</p>
          {/snippet}
        </SwitchRow>
      {/if}
      <HiddenDevNote cat="online" class="pt-1" />
    </Card.Content>
  </Card.Root>

  <StarOrgCard />
{/if}
