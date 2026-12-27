---
title: On-foot HUD panel pack
tags: [docs, plans, specs]
status: done
updated: 2026-12-25
---

# On-foot HUD panel pack

**Already shipped (checked 2026-12-25): no work.** The comparison missed it. The built-in design
**On foot** (`app/src/lib/designer/builtins/designs/on-foot.ts`, all five shapes) already lays out
the `foot` panel group (`builtins/panels/foot.ts`): `builtin-vitals` / `-vitals-large` (health,
oxygen, pulse, body temperature; since 2026-12-26 `builtin-vitals` also food and water, small,
"FOOD 82%" and "WATER 64%", in each of its shapes, coloured at the alert rules' 25 % and 10 %),
`builtin-air` (breathable, outside temperature, radiation,
gravity), `builtin-food-drink`, `builtin-body-warnings`, `builtin-zone` (law), `builtin-foot-actions`
and `builtin-emotes`; intoxication shows on the dashboard (`dash.ts`). Injuries have signals since
catalogue version 5: in words on `builtin-vitals`, and since 2026-12-27 on a body figure,
`builtin-body` (the `body` element), beside the vitals on every shape. Suit, weapon and ammunition
still have no signal. Kept below as written, for the record.

Part of [2.2 and 2.3](v2-2-v2-3-roadmap.md). Target: 2.2. Data only: no new signal, no code
beyond the pack (unless an element is missing).

## What the player gets

A built-in content pack **On foot** with panels for the display window and overlay: health,
oxygen, heart rate, body temperature against the environment, gravity, food, drink and
intoxication, from the `actor.*` signals (`crates/starorg-signals/src/table.rs`). One wide
panel (1280x360) and one compact overlay card. Alerts reuse the telemetry alert rules (low
oxygen, low health) where they exist.

## Decisions

| Question | Decision |
|---|---|
| Missing data | Injuries by tier, suit, armour, the weapon in hand and ammunition have no signal ([designer spec](v2-panel-designer.md), "No data"). Not shown, not faked; they come when a signal does. |
| When it shows | The pack's panels have a "show when on foot" rule if the designer's rule set can express it; else always. |
| Elements | Existing ones only (dial, levels, bar, progress, banner). |

## Tests

- The pack loads; every signal id it binds exists in the signal table; the mock telemetry
  drives every element (no "No data" placeholders on the mock).
- Owner: walk around in game with the display window on the pack.

## Open

- Whether to wait for an injuries signal before shipping (default: ship without).
