<script lang="ts">
  /**
   * The local MCP server's own settings (Settings > Add-ons > Plugins > Local MCP server;
   * docs/mcp.md), under its switch while it is on: the loopback URL, this run's token and
   * ready-to-paste client configs, the memory limit, what it answers, and the command that needs
   * no app. Off at every start.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import type { McpStatus } from '@/lib/contract/types';
  import { toast } from '@/lib/stores/toast.svelte';
  import { reminderText } from '@/lib/memory';
  import PluginSection from './PluginSection.svelte';
  import type { PluginInfo } from '@/lib/contract/plugins';
  import { ensureMemory, memory } from '@/lib/stores/memory.svelte';
  import MemoryLimitRow from '@/components/settings/MemoryLimitRow.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import DetailsToggle from '@/components/settings/DetailsToggle.svelte';
  import DetailsPanel from '@/components/settings/DetailsPanel.svelte';

  let { p }: { p: PluginInfo } = $props();

  let connMore = $state(false);

  $effect(() => ensureMemory());

  let st = $state<McpStatus | null>(null);
  let reveal = $state(false);

  const stamp = $derived(p.state.state);
  $effect(() => {
    void stamp;
    let stale = false;
    api
      .mcpStatus()
      .then((s) => !stale && (st = s))
      .catch((e) => !stale && toast('error', 'Could not read the MCP server state', toContractError(e).message));
    return () => (stale = true);
  });

  async function copy(text: string | null, what: string) {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      toast('success', `Copied ${what}`, what.includes('token') || what.includes('Claude') ? 'It holds this run’s token: paste it only into your own MCP client.' : null);
    } catch {
      toast('error', 'Copy failed', 'The clipboard is not available.');
    }
  }

  const masked = (t: string) => `${t.slice(0, 6)}${'•'.repeat(10)}${t.slice(-4)}`;
</script>

<div id="experimental" class="grid gap-2" data-setting-row>
  {#if !st}
    <Skeleton class="h-24 w-full" />
  {:else}
    <PluginSection title="Connection" summary={st.running && st.url ? st.url : 'Not running'} attention={p.state.state === 'failed' || !st.running}>
      {#if st.error && !st.running}
        <p class="text-destructive text-[12px]">Not started: {st.error}</p>
      {/if}
      {#if st.running && st.url && st.token}
        <div class="grid gap-2" role="group" aria-label="MCP server connection">
          <div class="flex flex-wrap items-center gap-2">
            <ToneBadge tone="success" label="Running" />
            <span class="mono min-w-0 flex-1 truncate text-[12px]" title={st.url}>{st.url}</span>
            <Button variant="ghost" size="xs" onclick={() => copy(st!.url, 'the URL')}><Copy aria-hidden="true" /> URL</Button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-muted-foreground w-12 text-[12px]">Token</span>
            <span class="mono min-w-0 flex-1 truncate text-[12px]">{reveal ? st.token : masked(st.token)}</span>
            <Button variant="ghost" size="xs" aria-pressed={reveal} onclick={() => (reveal = !reveal)}>
              {#if reveal}<EyeOff aria-hidden="true" /> Hide{:else}<Eye aria-hidden="true" /> Show{/if}
            </Button>
            <Button variant="ghost" size="xs" onclick={() => copy(st!.token, 'the token')}><Copy aria-hidden="true" /> Token</Button>
          </div>
          <div class="flex flex-wrap gap-2 pt-1">
            <Button size="sm" variant="outline" onclick={() => copy(st!.claude_code, 'the Claude Code command')}><Copy aria-hidden="true" /> Copy for Claude Code</Button>
            <Button size="sm" variant="outline" onclick={() => copy(st!.claude_desktop, 'the Claude Desktop config')}><Copy aria-hidden="true" /> Copy for Claude Desktop</Button>
            {#if st.setup_prompt}<Button size="sm" variant="outline" title="A prompt to paste into Claude Code: it connects itself to this server and checks that it worked" onclick={() => copy(st!.setup_prompt ?? null, 'the Claude Code setup prompt')}><Copy aria-hidden="true" /> Copy setup prompt</Button>{/if}
          </div>
          <p class="text-muted-foreground text-[12px]">
            Channels: {st.channels.length ? st.channels.join(', ') : 'none found'}. The token changes every time the server starts; copy the config again after a restart.
            <DetailsToggle controls="mcp-conn-more" bind:open={connMore} />
          </p>
          <DetailsPanel id="mcp-conn-more" open={connMore}>
            <p>Claude Code reads the token from <span class="mono">STARORG_MCP_CLIENT_TOKEN</span>: set it to the token in the terminal you start Claude Code from, so the token stays out of the command and the setup prompt (in Windows cmd.exe use double quotes around the header; PowerShell and Git Bash take the line as it is). Claude Desktop reaches the server through the <span class="mono">mcp-remote</span> bridge, a pinned release its <span class="mono">npx</span> downloads. The first question about a build reads the game files once (seconds to a minute). Requests show in Activity.</p>
          </DetailsPanel>
        </div>
      {/if}
    </PluginSection>
    {#if !app.settings?.advanced.developer_mode}
      <!-- The limit also holds MCP extractions; Advanced only shows it with Developer mode on. -->
      <PluginSection title="Memory" summary={memory.status ? `Limit ${memory.status.limit_gb} GB a worker` : ''}><MemoryLimitRow /></PluginSection>
    {/if}
    <PluginSection title="What it answers" summary="Read only; nothing is sent anywhere">
      <div class="text-muted-foreground grid gap-1.5 text-[12px]">
        <p>For Claude Code or Claude Desktop: items, where to get them, missions, strings, changes between channels. Listens on 127.0.0.1 only, needs a token made fresh at each start, and stops when you switch it off or close the app.</p>
        <p data-memory-reminder>Your owned blueprints and character names go only to that local client; nothing is sent anywhere. Reading a dataset the first time: {reminderText(memory.status)}</p>
      </div>
    </PluginSection>
    <PluginSection title="Without the app" summary="A command, no token">
      <p class="text-muted-foreground text-[12px]">Over stdio (no token): <span class="mono text-foreground">{st.stdio}</span></p>
      <div class="flex flex-wrap gap-2">
        <Button variant="outline" size="sm" onclick={() => copy(st!.stdio, 'the command')}><Copy aria-hidden="true" /> Copy command</Button>
        {#if st.stdio_prompt}<Button variant="outline" size="sm" title="A prompt to paste into Claude Code: it sets up the command line server once (no token)" onclick={() => copy(st!.stdio_prompt ?? null, 'the setup prompt')}><Copy aria-hidden="true" /> Prompt for Claude Code</Button>{/if}
        {#if st.chat_prompt}<Button variant="outline" size="sm" title="A prompt to paste into the Claude chat app (Claude Desktop): it walks you through adding the command line server to the app's config file" onclick={() => copy(st!.chat_prompt ?? null, 'the setup prompt')}><Copy aria-hidden="true" /> Prompt for Claude chat</Button>{/if}
      </div>
    </PluginSection>
  {/if}
</div>
