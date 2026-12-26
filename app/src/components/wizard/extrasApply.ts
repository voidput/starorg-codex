/**
 * Runs the Plugins step's changes when setup applies (SetupWizard `run`), before the game text.
 * Never throws: a change that cannot be made is a "failed" follow-up on the Apply page, and setup
 * goes on. Safe to run again (Try again): only rows whose tick differs from their state change.
 */
import { toContractError } from "@/lib/contract/client";
import { pluginsApi } from "@/lib/contract/plugins";
import { lan } from "@/lib/stores/lan.svelte";
import { overlay } from "@/lib/stores/overlay.svelte";
import { plugins } from "@/lib/stores/plugins.svelte";
import {
  LAN,
  MCP,
  OVERLAY,
  extraChanges,
  failedFollowUp,
  setupFollowUp,
  type ExtraRow,
  type Extras,
  type FollowUp,
} from "./extras";

export async function applyExtras(
  rows: readonly ExtraRow[],
  wish: Extras,
): Promise<FollowUp[]> {
  const out: FollowUp[] = [];
  for (const c of extraChanges(rows, wish)) {
    try {
      // The MCP server asks how much memory its workers may take before it runs: that question
      // is on its page, so setup leaves it off and links there.
      if (c.id === MCP && c.on) {
        const f = setupFollowUp(rows, c);
        if (f) out.push(f);
        continue;
      }
      let why: string | null = null;
      if (c.id === OVERLAY) {
        const port = overlay.status?.port;
        if (port === undefined) why = "Could not read the overlay settings.";
        else if (!(await overlay.configure(c.on, port)))
          why = overlay.error ?? "The overlay could not be changed.";
      } else if (c.id === LAN) {
        const s = lan.status?.settings;
        if (!s) why = "Could not read the LAN view settings.";
        else if (!(await lan.configure({ ...s, enabled: c.on })))
          why = lan.error ?? "LAN view could not be changed.";
      } else {
        const r = await pluginsApi.setEnabled(c.id, c.on);
        plugins.take(r.list);
        if (r.outcome === "refused")
          why = r.message ?? "The plugin refused the change.";
        else if (r.outcome === "needs_confirm")
          why = `Left on: ${r.pauses.map((p) => p.name).join(" and ")} use${r.pauses.length === 1 ? "s" : ""} it.`;
      }
      if (why) out.push(failedFollowUp(rows, c.id, why));
      else {
        const f = setupFollowUp(rows, c);
        if (f) out.push(f);
      }
    } catch (e) {
      out.push(failedFollowUp(rows, c.id, toContractError(e).message));
    }
  }
  return out;
}
