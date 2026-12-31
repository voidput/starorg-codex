<script lang="ts">
  /**
   * "Let an assistant draft cockpit designs" on the Local MCP server's page (docs/mcp.md): off by
   * default, kept in the settings file. It is there with the server off too, because the command
   * line server (`starorg-codex mcp`) runs without it and reads the same switch.
   */
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import { drafts } from '@/lib/stores/designDrafts.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let on = $state<boolean | null>(null);
  let busy = $state(false);

  $effect(() => {
    let live = true;
    api
      .mcpStatus()
      .then((s) => live && (on = s.design_drafts ?? false))
      .catch(() => {});
    return () => {
      live = false;
    };
  });

  async function set(v: boolean) {
    busy = true;
    try {
      on = (await api.setMcpDesignDrafts(v)).design_drafts ?? false;
    } catch (e) {
      toast('error', 'Not changed', toContractError(e).message);
    } finally {
      busy = false;
    }
    // Starts (or ends) the watch of the drafts folder.
    void drafts.load();
  }
</script>

<div id="mcp-drafts" class="scroll-mt-4 rounded-lg border px-3 py-2">
  <SwitchRow
    id="mcp-design-drafts"
    label="Let an assistant draft cockpit designs"
    hint="The names and texts in your designs and your comments on a draft go to the assistant you connected. It only hands in drafts: nothing is saved until you do it on the Cockpits page."
    checked={on ?? false}
    disabled={busy || on === null}
    onchange={(v) => void set(v)}
  >
    {#snippet details()}
      <p>The assistant can read your designs, panels and looks and the ready-made ones, hand in a new or a changed one, and ask for a drawing of it with made-up values. It cannot save, replace or delete a design, open a display or press a button, and it gets no live values and no names of your devices or screens.</p>
      <p class="mt-1">Reconnect your assistant once after you turn this on (in Claude Code: /mcp): it reads the list of tools when it connects. It works with the command line server too, with the server above switched off.</p>
      <p class="mt-1">In a draft's live view you follow its changes, comment on any part, and can show it on one of your displays with dead keys. The assistant reads comments only while it runs and asks: say "check my comments" in its chat when it has stopped.</p>
      <p class="mt-1">Drafts wait on the Cockpits page, which is in the sidebar while Live telemetry is on.</p>
    {/snippet}
  </SwitchRow>
</div>
