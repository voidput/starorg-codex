<script lang="ts">
  /**
   * Settings > Game: Install (game folder, channels, default channel, "Always apply automatically
   * when needed", "Show older channels", run setup again, re-scan), Launch hooks and Game data
   * (prebuilt datasets).
   */
  import Wand from '@lucide/svelte/icons/wand-sparkles';
  import FolderSearch from '@lucide/svelte/icons/folder-search';
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import PathText from '@/components/common/PathText.svelte';
  import HooksCard from '@/components/settings/HooksCard.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import { statusView } from '@/lib/format';
  import { hiddenOlder, hiddenReason } from '@/lib/channelvis';
  import { patchSettings } from '@/lib/settingsNav.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  const titleCls = 'focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2';
  /** Settings > Look > "Show internal names": the Wine prefix path. */
  const internal = $derived(app.internalNames);
  /** Channels older than LIVE (or a HOTFIX that is the same as LIVE), hidden or not (the note under "Show older channels"). */
  const older = $derived(hiddenOlder(app.allChannels));
  /** Set-up channels for "Default channel"; a saved default that is hidden as older stays listed, marked. */
  const defaultOptions = $derived.by(() => {
    const opts = app.channels.filter((c) => c.set_up).map((c) => ({ id: c.channel, label: c.channel }));
    const d = app.settings?.default_channel;
    if (d && !opts.some((o) => o.id === d) && app.allChannels.some((c) => c.channel === d && c.set_up)) opts.push({ id: d, label: `${d} (hidden)` });
    return opts;
  });

  let rescanning = $state(false);
  /** Re-scan looks for installs again (discover_installs), then reloads the overview. */
  async function rescan() {
    rescanning = true;
    try {
      const found = await api.discoverInstalls(false);
      toast('success', `Found ${found.length} install${found.length === 1 ? '' : 's'}`, found.map((f) => f.found_by_label).join(', ') || null);
    } catch (e) {
      toast('error', 'Re-scan failed', toContractError(e).message);
    } finally {
      rescanning = false;
      await app.refresh();
    }
  }
</script>

{#if app.settings}
  {@const s = app.settings}
  <Card.Root id="game">
    <Card.Header>
      <Card.Title tabindex={-1} class={titleCls}>Install</Card.Title>
    </Card.Header>
    <Card.Content class="grid gap-3.5">
      {#if app.install}
        <div class="grid min-w-0 gap-0.5">
          <PathText path={app.install.root} />
          <div class="text-muted-foreground text-xs">Found by {app.install.found_by_label}{#if internal && app.install.prefix}{' · '}Wine prefix <PathText path={app.install.prefix} class="font-sans" />{/if}</div>
        </div>
        <ul class="grid grid-cols-[minmax(4.5rem,max-content)_max-content_minmax(0,1fr)] items-center gap-x-4 gap-y-1.5" aria-label="Channels">
          {#each app.channels as c (c.channel)}
            {@const v = statusView(c.status, c.set_up)}
            <li class="col-span-full grid grid-cols-subgrid items-center">
              <span class="font-medium">{c.channel}</span>
              <span class="justify-self-start"><ToneBadge tone={v.tone} label={v.label} /></span>
              <span class="text-muted-foreground min-w-0 text-xs">{v.hint}</span>
            </li>
          {/each}
        </ul>
        <div class="flex flex-wrap items-center gap-3" id="set-default-channel">
          <span class="w-32">Default channel</span>
          <SelectField
            ariaLabel="Default channel"
            options={defaultOptions}
            value={s.default_channel}
            placeholder="First set-up channel"
            onchange={(v) => patchSettings((x) => (x.default_channel = v))}
          />
        </div>
      {:else}
        <p class="text-muted-foreground">No game install chosen yet. Run setup to pick one.</p>
      {/if}
      <SwitchRow
        id="set-auto-apply"
        label="Always apply automatically when needed"
        hint="When a channel needs a re-apply (a game update, changed settings), apply it once the game is closed: when the game closes, when the app starts and after a game update. Only while StarOrg Codex runs (in the tray too)."
        checked={s.auto_apply ?? false}
        onchange={(v) => patchSettings((x) => (x.auto_apply = v))}
      >
        {#snippet details()}
          <p>Off by default. It is the same apply as the button: the same checks, a backup first, the progress at the top and a line in Activity ("Applied automatically (game closed)").</p>
          <p>Never while the game runs, never over another tool's text file, and once per game build and set of changes while the app runs: an apply that fails is not tried again until something changes or the app starts again. One stopped by a safety check (the launcher installing, a launch hook holding the channel) is tried again at the next game close, app start or game update. Apply, Remove or Restore by hand any time; they win over a waiting automatic apply.</p>
          <p>Without it, click Apply while the game runs to apply once when it closes.</p>
        {/snippet}
      </SwitchRow>
      <SwitchRow
        id="set-older-channels"
        label="Show older channels"
        hint="Also lists channels older than LIVE, and a HOTFIX that is the same version as LIVE: in the channel switcher, on Home, in the channel lists and in Diff."
        checked={s.show_older_channels ?? false}
        onchange={(v) => patchSettings((x) => (x.show_older_channels = v))}
      />
      <div id="set-older-channels-note" class="text-muted-foreground -mt-2.5 pl-[42px] text-xs">
        {#if !older.length}
          No channel is hidden right now.
        {:else if s.show_older_channels}
          Shown although older than LIVE or the same: {older.map((h) => `${h.channel} (${h.version})`).join(', ')}.
        {:else}
          <ul class="m-0 grid list-none gap-0.5 p-0" aria-label="Hidden channels">
            {#each older as h (h.channel)}<li>{hiddenReason(h)}</li>{/each}
          </ul>
        {/if}
      </div>
      <div class="flex flex-wrap gap-2">
        <Button id="set-setup-again" variant="outline" size="sm" onclick={() => (app.wizard = true)}><Wand aria-hidden="true" /> Run setup again</Button>
        <Button id="set-rescan" variant="outline" size="sm" disabled={rescanning} onclick={rescan}><FolderSearch aria-hidden="true" /> {rescanning ? 'Looking…' : 'Re-scan for installs'}</Button>
      </div>
    </Card.Content>
  </Card.Root>

  <HooksCard />

  <Card.Root id="game-data">
    <Card.Header>
      <Card.Title tabindex={-1} class={titleCls}>Game data</Card.Title>
    </Card.Header>
    <Card.Content>
      <SwitchRow
        id="data-prebuilt"
        label="Download prebuilt game data when it matches your build"
        hint="Faster than reading Data.p4k; your game text is always read from your own files."
        checked={s.data?.prebuilt_dumps ?? true}
        onchange={(v) => patchSettings((x) => (x.data = { ...x.data, prebuilt_dumps: v }))}
      >
        {#snippet details()}
          <p>On by default. When the exact build you have installed is published, the datasets the app can use are downloaded from github.com instead of being read from Data.p4k, each checked by checksum and shape.</p>
          <p>The request names your game build number; it sends nothing about you. No match, a failed check or no network: read from Data.p4k as before. Off: data downloaded before is read from Data.p4k again.</p>
          <p>The same switch fetches the published first-seen index (which game version added each blueprint and mission, for "Added in" on Blueprints) about once a day (an hour after a failed try), in the background; that request names only the file. Off: "Added in" uses only the builds this app has read on this PC.</p>
          <p>Activity says per step what was downloaded and what was read on this PC.</p>
        {/snippet}
      </SwitchRow>
    </Card.Content>
  </Card.Root>
{/if}
