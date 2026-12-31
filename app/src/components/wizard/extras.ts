/**
 * The setup wizard's switches: which plugins the player wants on, plus the stream overlay
 * (OBS) and LAN view, which are app features with their own switch and not plugins yet (the
 * overlay becomes one in P4 of docs/plans/specs/v2-plugin-framework.md). Pure functions, so
 * tests run them with node (tests/setup-plugins.test.ts).
 *
 * A tick is turned on when setup applies. One that needs more than a switch (Live telemetry's
 * connection, the relay's address, the MCP server's memory question, pairing a device, adding
 * the overlay to OBS) is turned on where it can be and listed on the Apply page with a way to
 * its settings ("Finish setting up").
 */
import type { PluginInfo } from "../../lib/contract/plugins.ts";

export const TELEMETRY = "tools.starorg.telemetry";
export const MCP = "tools.starorg.mcp";
export const RELAY = "tools.starorg.relay";
/** Plugins under "More" in setup's first step, in this order: the ones that need setting up.
 *  They are listed although experimental (every built-in plugin is), and say so. */
export const SETUP_PLUGINS: readonly string[] = [
  RELAY,
  "tools.starorg.joysticks",
  "tools.starorg.virpil",
  MCP,
  "tools.starorg.bridge",
];
/** Row ids of the two app features listed with the plugins. */
export const OVERLAY = "overlay";
export const LAN = "lan";

export interface ExtraRow {
  id: string;
  name: string;
  description: string;
  /** Ids of rows it needs on (Live telemetry for most). */
  requires: string[];
  /** On now. */
  on: boolean;
  /** What is left after the switch; null when the switch is all. */
  setup: string | null;
  experimental?: boolean;
}

/** Ticks by row id; a row with no entry keeps its current state. */
export type Extras = Record<string, boolean>;

const SETUP: Record<string, string> = {
  [TELEMETRY]: "Choose how it connects to the game.",
  [MCP]: "Choose how much memory it may use, then turn it on.",
  [RELAY]: "Enter the relay address. Nothing is sent until you start it.",
  [OVERLAY]: "Add it to OBS as a browser source.",
  [LAN]: "Pair your phone or tablet.",
};

/** Not offered in setup: experimental plugins, and ones this build or PC does not have. */
export function offered(p: PluginInfo): boolean {
  return !p.experimental && p.state.state !== "unavailable";
}

/** The rows of "More": {@link SETUP_PLUGINS} this build and PC have, in that order. Not one the player would have to install first (the relay). */
export function moreRows(plugins: readonly PluginInfo[]): ExtraRow[] {
  return SETUP_PLUGINS.flatMap((id) =>
    plugins
      .filter((p) => p.id === id && p.state.state !== "unavailable" && !(p.package && !p.package.installed))
      .map((p) => ({ ...pluginRow(p), experimental: p.experimental })),
  );
}

function pluginRow(p: PluginInfo): ExtraRow {
  return {
    id: p.id,
    name: p.name,
    description: p.description,
    requires: p.requires.map((r) => r.id),
    on: p.enabled,
    setup: SETUP[p.id] ?? null,
  };
}

export interface FeatureState {
  available: boolean;
  enabled: boolean;
}

/**
 * The rows of the step: the offered plugins in the host's order, then the overlay and LAN view
 * when this build has them (both need Live telemetry).
 */
export function extraRows(
  plugins: readonly PluginInfo[],
  overlay: FeatureState | null,
  lan: FeatureState | null,
): ExtraRow[] {
  const rows: ExtraRow[] = plugins.filter(offered).map(pluginRow);
  const telemetry = rows.some((r) => r.id === TELEMETRY) ? [TELEMETRY] : [];
  if (overlay?.available) {
    rows.push({
      id: OVERLAY,
      name: "Stream overlay (OBS)",
      description:
        "Ship status, alerts and the tracked contract as a transparent OBS browser source, served only on this PC.",
      requires: telemetry,
      on: overlay.enabled,
      setup: SETUP[OVERLAY]!,
    });
  }
  if (lan?.available) {
    rows.push({
      id: LAN,
      name: "LAN view",
      description:
        "Live data on your phone or tablet on the same network. Only devices you pair can see it.",
      requires: telemetry,
      on: lan.enabled,
      setup: SETUP[LAN]!,
    });
  }
  return rows;
}

/** The tick of a row: the player's choice, else its current state. */
export function wanted(
  rows: readonly ExtraRow[],
  wish: Extras,
  id: string,
): boolean {
  return wish[id] ?? rows.find((r) => r.id === id)?.on ?? false;
}

/**
 * Ticks a row. Ticking one also ticks what it needs; unticking one unticks what needs it, so
 * setup never asks the host for a plugin without its provider.
 */
export function setWish(
  rows: readonly ExtraRow[],
  wish: Extras,
  id: string,
  on: boolean,
): Extras {
  const next = { ...wish, [id]: on };
  const walk = (at: string, seen: Set<string>) => {
    if (seen.has(at)) return;
    seen.add(at);
    const row = rows.find((r) => r.id === at);
    if (on)
      for (const r of row?.requires ?? []) ((next[r] = true), walk(r, seen));
    else
      for (const r of rows.filter((x) => x.requires.includes(at)))
        ((next[r.id] = false), walk(r.id, seen));
  };
  walk(id, new Set());
  return next;
}

export interface ExtraChange {
  id: string;
  on: boolean;
}

/**
 * What setup changes, in an order the host accepts: turned on, providers first; turned off,
 * the ones that need others first. Rows whose tick matches their state are left alone, so a
 * second run changes nothing.
 */
export function extraChanges(
  rows: readonly ExtraRow[],
  wish: Extras,
): ExtraChange[] {
  const depth = (id: string, seen = new Set<string>()): number => {
    if (seen.has(id)) return 0;
    seen.add(id);
    const r = rows.find((x) => x.id === id);
    return r && r.requires.length
      ? 1 + Math.max(...r.requires.map((q) => depth(q, seen)))
      : 0;
  };
  const changed = rows.filter(
    (r) => wish[r.id] !== undefined && wish[r.id] !== r.on,
  );
  const ons = changed
    .filter((r) => wish[r.id])
    .sort((a, b) => depth(a.id) - depth(b.id));
  const offs = changed
    .filter((r) => !wish[r.id])
    .sort((a, b) => depth(b.id) - depth(a.id));
  return [...ons, ...offs].map((r) => ({ id: r.id, on: !!wish[r.id] }));
}

/** A ticked row the Apply page lists with a way to its settings. */
export interface FollowUp {
  id: string;
  name: string;
  text: string;
  /** The switch could not be set (refused, or failed): `text` says why. */
  failed: boolean;
}

/** A row this setup turned on that needs more than the switch; null for the others. */
export function setupFollowUp(
  rows: readonly ExtraRow[],
  c: ExtraChange,
): FollowUp | null {
  const r = rows.find((x) => x.id === c.id);
  return c.on && r?.setup
    ? { id: r.id, name: r.name, text: r.setup, failed: false }
    : null;
}

/** A change that did not happen, with why. */
export function failedFollowUp(
  rows: readonly ExtraRow[],
  id: string,
  why: string,
): FollowUp {
  return {
    id,
    name: rows.find((r) => r.id === id)?.name ?? id,
    text: why,
    failed: true,
  };
}

/** Review: the ticked rows by name. */
export function extrasSummary(rows: readonly ExtraRow[], wish: Extras): string {
  const on = rows.filter((r) => wanted(rows, wish, r.id)).map((r) => r.name);
  return on.length ? on.join(", ") : "None";
}
