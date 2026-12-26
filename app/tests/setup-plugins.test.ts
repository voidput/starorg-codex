// The setup wizard's Plugins step (components/wizard/extras.ts): which rows it offers, how a tick
// pulls in what a plugin needs, and the order setup sends the switches in. Run: npm test.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  LAN,
  MCP,
  OVERLAY,
  RELAY,
  TELEMETRY,
  extraChanges,
  extraRows,
  extrasSummary,
  failedFollowUp,
  setWish,
  setupFollowUp,
  wanted,
} from "../src/components/wizard/extras.ts";
import {
  emptyDraft,
  loadDraft,
  STEPS,
} from "../src/components/wizard/draft.svelte.ts";

const plugin = (id: string, over: object = {}) => ({
  id,
  name: id.split(".").pop()!,
  description: `${id} line`,
  version: "1.0.0",
  kinds: [],
  experimental: false,
  session_only: false,
  tier: "Built-in",
  enabled: false,
  state: { state: "off" },
  activity: null,
  requires: [] as { id: string; name: string }[],
  optional: [],
  used_by: [],
  held_by: [],
  grants: [],
  setup: null,
  note: null,
  ...over,
});
const needsTelemetry = {
  requires: [{ id: TELEMETRY, name: "Live telemetry" }],
};
const list = [
  plugin(TELEMETRY),
  plugin("tools.starorg.bridge", needsTelemetry),
  plugin(RELAY, needsTelemetry),
  plugin(MCP),
  plugin("tools.starorg.nav", { enabled: true, state: { state: "running" } }),
  plugin("tools.starorg.virpil", { ...needsTelemetry, experimental: true }),
  plugin("tools.starorg.gone", {
    state: { state: "unavailable", why: "not_in_this_build", provider: null },
  }),
] as never[];
const rows = extraRows(
  list,
  { available: true, enabled: false },
  { available: true, enabled: false },
);

test("offers the plugins, then the overlay and LAN view; not experimental or missing ones", () => {
  assert.deepEqual(
    rows.map((r) => r.id),
    [
      TELEMETRY,
      "tools.starorg.bridge",
      RELAY,
      MCP,
      "tools.starorg.nav",
      OVERLAY,
      LAN,
    ],
  );
  assert.deepEqual(rows.find((r) => r.id === OVERLAY)!.requires, [TELEMETRY]);
  assert.equal(
    rows.find((r) => r.id === OVERLAY)!.name,
    "Stream overlay (OBS)",
  );
  const none = extraRows(list, { available: false, enabled: false }, null);
  assert.ok(
    !none.some((r) => r.id === OVERLAY || r.id === LAN),
    "a build without them does not list them",
  );
});

test("a row keeps its state until ticked", () => {
  assert.equal(wanted(rows, {}, "tools.starorg.nav"), true);
  assert.equal(wanted(rows, {}, TELEMETRY), false);
  assert.deepEqual(
    extraChanges(rows, {}),
    [],
    "nothing ticked: nothing changes",
  );
});

test("ticking the overlay ticks Live telemetry; unticking telemetry unticks what needs it", () => {
  let w = setWish(rows, {}, OVERLAY, true);
  assert.equal(w[TELEMETRY], true);
  w = setWish(rows, w, RELAY, true);
  w = setWish(rows, w, TELEMETRY, false);
  assert.equal(w[OVERLAY], false);
  assert.equal(w[RELAY], false);
  assert.equal(w[LAN], false);
});

test("switches go providers first when on, dependents first when off; a second run changes nothing", () => {
  const on = setWish(
    rows,
    setWish(rows, {}, OVERLAY, true),
    "tools.starorg.nav",
    false,
  );
  assert.deepEqual(extraChanges(rows, on), [
    { id: TELEMETRY, on: true },
    { id: OVERLAY, on: true },
    { id: "tools.starorg.nav", on: false },
  ]);
  const after = rows.map((r) => ({ ...r, on: wanted(rows, on, r.id) }));
  assert.deepEqual(extraChanges(after, on), []);
  const off = { [TELEMETRY]: false, [OVERLAY]: false };
  assert.deepEqual(
    extraChanges(after, off).map((c) => c.id),
    [OVERLAY, TELEMETRY],
  );
});

test("follow-ups: rows that need more than the switch, and failed switches", () => {
  assert.match(
    setupFollowUp(rows, { id: RELAY, on: true })!.text,
    /relay address/,
  );
  assert.match(setupFollowUp(rows, { id: OVERLAY, on: true })!.text, /OBS/);
  assert.equal(
    setupFollowUp(rows, { id: "tools.starorg.nav", on: true }),
    null,
  );
  assert.equal(
    setupFollowUp(rows, { id: RELAY, on: false }),
    null,
    "turning off needs nothing more",
  );
  assert.deepEqual(failedFollowUp(rows, MCP, "why"), {
    id: MCP,
    name: "mcp",
    text: "why",
    failed: true,
  });
});

test("review lists the ticked rows by name", () => {
  assert.equal(extrasSummary(rows, {}), "nav");
  assert.equal(extrasSummary(rows, { "tools.starorg.nav": false }), "None");
  assert.equal(
    extrasSummary(rows, setWish(rows, {}, LAN, true)),
    "telemetry, nav, LAN view",
  );
});

test("the Plugins step sits after Preferences; an older draft keeps its place", () => {
  assert.deepEqual(
    STEPS.map((s) => s.id),
    [
      "install",
      "channels",
      "enhancements",
      "prefs",
      "plugins",
      "review",
      "apply",
    ],
  );
  const store = new Map<string, string>();
  (globalThis as { localStorage?: unknown }).localStorage = {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => store.set(k, v),
    removeItem: (k: string) => store.delete(k),
  };
  const { extras: _, ...old } = { ...emptyDraft(), reached: 4 };
  store.set("starorg:setup-draft", JSON.stringify(old));
  assert.equal(loadDraft()!.reached, 5, "old Review (4) is Review (5) now");
  assert.deepEqual(loadDraft()!.extras, {});
  store.set(
    "starorg:setup-draft",
    JSON.stringify({ ...emptyDraft(), reached: 4 }),
  );
  assert.equal(loadDraft()!.reached, 4, "a new draft at Plugins stays there");
  delete (globalThis as { localStorage?: unknown }).localStorage;
});
