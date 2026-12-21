<script lang="ts">
  /**
   * Footer -> Privacy (docs/privacy.md): what leaves the computer, from the live settings. By
   * default only prebuilt game data and patch repositories; each network feature is listed with
   * its current state and what it would send.
   */
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { api } from '@/lib/contract/client';
  import type { McpStatus } from '@/lib/contract/types';
  import { app } from '@/lib/stores/app.svelte';
  import { updates } from '@/lib/stores/update.svelte';
  import { storeManaged } from '@/lib/update';

  let { open = $bindable(false) }: { open: boolean } = $props();
  let mcp = $state<McpStatus | null>(null);

  $effect(() => {
    if (!open) return;
    let stale = false;
    api
      .mcpStatus()
      .then((s) => !stale && (mcp = s))
      .catch(() => !stale && (mcp = null));
    return () => (stale = true);
  });

  const net = $derived(app.settings?.network ?? null);
  const so = $derived(app.settings?.starorg ?? null);
  const host = $derived(so?.environment === 'dev' ? 'dev.starorg.tools' : 'starorg.tools');
  const anyStarOrg = $derived(!!so && (so.push_blueprints || so.pull_blueprints || so.pull_fleet));
  const store = $derived(storeManaged(updates.status));
  type Row = { name: string; on: boolean; state: string; what: string; sub?: { name: string; on: boolean; what: string }[] };
  const rows = $derived<Row[]>([
    store
      ? {
          name: 'Check for updates (Microsoft Store)',
          on: !!net?.check_updates,
          state: net?.check_updates ? 'On' : 'Off',
          what: 'Never contacts GitHub. Asks Windows whether the Microsoft Store has an update waiting for this app (at most once a day, once more right after the app was updated, or when you press Check now). What Windows and the Store send for that is up to them; the app adds nothing of its own. The Store downloads and installs updates; the app never does. Off: nothing is asked.',
        }
      : {
          name: 'Check for updates',
          on: !!net?.check_updates,
          state: net?.check_updates ? 'On' : 'Off',
          what: 'Asks api.github.com for the release list (at most once a day, or when you press Check now). Sends only the app name and version. Installing an update downloads it from github.com.',
        },
    {
      name: 'Prebuilt game data (Settings -> Game)',
      on: app.settings?.data?.prebuilt_dumps ?? true,
      state: (app.settings?.data?.prebuilt_dumps ?? true) ? 'On, when the build matches' : 'Off',
      what: 'When you read game data, asks api.github.com whether voidput/sc-gamedata-dumps has the exact build you have installed (the request names the game build number, e.g. 4.10.201.48085; no personal data), and if so downloads the datasets it can use from raw.githubusercontent.com, checked by checksum. Sends only the app name and version: no token, no install id, nothing about you or your game. No match, a failed check or no network: read from Data.p4k on this computer as before. The game text is always read from Data.p4k. About once a day (an hour after a failed try) it also fetches first-seen.json from the same repository (for "Added in" on Blueprints); that request names only the file.',
    },
    {
      name: 'Patch repositories (Settings -> Online and privacy)',
      on: app.settings?.patch_repos?.download ?? true,
      state: (app.settings?.patch_repos?.download ?? true) ? 'On' : 'Off',
      what: 'On by default. Asks github.com for new text fixes from the official repository and from repositories you added (api.github.com for the repository record, its newest commit and two folder listings, raw.githubusercontent.com for the patch files), at app start, when Patches opens, on Check now and on Fetch when you add one; at most every 6 hours per repository unless you ask. The request names only the repository; it sends nothing about you or your game, and no token. Each file is checked and read as data only. Off: nothing is requested; patches already downloaded keep applying.',
    },
    {
      name: 'Published LIVE builds for Diff',
      on: !!net?.published_dumps,
      state: net?.published_dumps ? 'On (Developer mode)' : 'Off',
      what: 'Developer mode only. The Datasets and Diff screens ask api.github.com for the release list of voidput/sc-gamedata-dumps; Download on Datasets, or picking a published build in the A or B list of Diff, fetches that build from api.github.com and raw.githubusercontent.com, checked by checksum. Sends only the app name and version: no token, no install id. Used by Diff only; applying always reads Data.p4k on this computer.',
    },
    {
      name: `StarOrg Tools (${host})`,
      on: !!net?.starorg,
      state: net?.starorg ? (so?.auto_sync && anyStarOrg ? 'On, after game exit' : 'On') : 'Off',
      what: `Only after you sign in at ${host} in your browser (Discord sign-in there). Sign-in: a one-time code and a check value; the token stays on this computer (system keyring, or a private file when there is none) and goes only to ${host}. Sign out revokes it there only while this switch is on. Then only what the switches below allow.`,
      sub: [
        { name: 'Push owned blueprints', on: !!net?.starorg && !!so?.push_blueprints, what: `Blueprint ids of the ticked characters and when each was received (when Game.log or StarOrg Tools says so), to ${host}. Never character names, ids or log text; never removals.` },
        { name: 'Pull owned blueprints', on: !!net?.starorg && !!so?.pull_blueprints, what: `Reads your owned list from ${host}. Sends only the request with your token. Pushing first downloads the public blueprint list (no token).` },
        { name: 'Pull fleet/hangar', on: !!net?.starorg && !!so?.pull_fleet, what: `Reads your hangar from ${host}. Sends only the request with your token.` },
      ],
    },
    {
      name: 'UEX market data (api.uexcorp.space)',
      on: !!net?.uex,
      state: net?.uex ? 'On, when you press Fetch now' : 'Off',
      what: 'Downloads where items are sold (UEX Corp, player-reported) when you press Fetch now, into the UEX folder for the Buy line. Sends the app name and version, and your UEX token if you saved one (kept in the system keyring or a private file, sent only to api.uexcorp.space). Nothing else: no install id, no game data.',
    },
    {
      name: 'Import blueprints from Game.log',
      on: !!so?.import_game_log,
      state: so?.import_game_log ? 'On (local)' : 'Off',
      what: 'Reads the game logs on this computer for received blueprints and your character names. Nothing is sent; off, the logs are not read.',
    },
    {
      name: 'Local MCP server',
      on: !!mcp?.running,
      state: mcp?.running ? 'Running' : 'Off',
      what: 'Answers AI assistants on this computer only (127.0.0.1, token required). Makes no network request itself.',
    },
  ]);

  function settings() {
    open = false;
    app.settingsSection = 'network';
    app.go('settings');
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content class="max-h-[85vh] overflow-y-auto sm:max-w-xl">
    <Dialog.Header>
      <Dialog.Title class="flex items-center gap-2"><ShieldCheck class="text-success size-5" aria-hidden="true" /> Privacy</Dialog.Title>
      <Dialog.Description>StarOrg Codex has no telemetry, analytics, crash upload or account of its own.</Dialog.Description>
    </Dialog.Header>
    <div class="grid gap-3 text-[13px]">
      <p>
        Everything happens on this computer: it reads your game files and writes the game's text file, one line in
        <span class="mono">USER.cfg</span>, and its own settings, backups and cache. With the default settings the app's own
        code makes <strong>two kinds of request</strong>: prebuilt game data and patch repositories. Turn both off and it makes none.
      </p>
      <p class="text-muted-foreground">Only these features talk to anything; each other one is off until you turn it on:</p>
      <ul class="grid gap-2">
        {#each rows as r (r.name)}
          <li class="rounded-md border p-2.5">
            <div class="flex items-center justify-between gap-2">
              <span class="font-medium">{r.name}</span>
              <ToneBadge tone={r.on ? 'info' : 'muted'} label={r.state} />
            </div>
            <p class="text-muted-foreground mt-1 text-[12.5px]">{r.what}</p>
            {#if r.sub}
              <ul class="mt-2 grid gap-1.5 border-l pl-3">
                {#each r.sub as x (x.name)}
                  <li>
                    <div class="flex items-center justify-between gap-2">
                      <span class="text-[12.5px]">{x.name}</span>
                      <ToneBadge tone={x.on ? 'info' : 'muted'} label={x.on ? 'On' : 'Off'} />
                    </div>
                    <p class="text-muted-foreground text-[12px]">{x.what}</p>
                  </li>
                {/each}
              </ul>
            {/if}
          </li>
        {/each}
      </ul>
      <p class="text-muted-foreground text-[12.5px]">
        Like any web request, the GitHub, StarOrg Tools and UEX ones show your IP address to that server. Diagnostics exports
        are files you save and share yourself, with your user name and paths replaced. Full policy:
        <span class="mono">docs/privacy.md</span> in the GitHub repository.
      </p>
    </div>
    <Dialog.Footer>
      <Button variant="outline" onclick={settings}>Online settings</Button>
      <Button onclick={() => (open = false)}>Close</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
