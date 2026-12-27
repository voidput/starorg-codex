/**
 * Panel overlay sources (docs/plans/specs/v2-panel-designer.md 7) as the designer keeps them: in
 * the layouts document's `overlays` map by slot (`panel-1`..`panel-8`, the routes the overlay
 * server answers), each `{ name, panel, look, w, h, crime_stat, teammates }`. The server (Rust,
 * overlay/panels.rs) reads the same map and checks it again. Pure; node tests
 * (tests/designerpaneloverlay.test.ts).
 */
import { cleanText } from './text.ts';

export const PANEL_SLOTS = ['panel-1', 'panel-2', 'panel-3', 'panel-4', 'panel-5', 'panel-6', 'panel-7', 'panel-8'] as const;
export type PanelSlot = (typeof PANEL_SLOTS)[number];
export const OVERLAY_W = [120, 3840] as const;
export const OVERLAY_H = [40, 2160] as const;

export interface OverlaySource {
  name: string;
  panel: string;
  look: string;
  w: number;
  h: number;
  /** CrimeStat values on this source (off by default, as on the preset overlays). */
  crime_stat: boolean;
  /** The relay's teammates in the panel's team parts on this source (off by default). */
  teammates?: boolean;
}

const ID = /^[A-Za-z0-9_-]{1,64}$/;
const isSlot = (v: unknown): v is PanelSlot => typeof v === 'string' && (PANEL_SLOTS as readonly string[]).includes(v);
const int = (v: unknown, [lo, hi]: readonly [number, number], d: number) => (typeof v === 'number' && Number.isInteger(v) && v >= lo && v <= hi ? v : d);

/** The `overlays` map read: slots only, fields by allowlist. */
export function parseOverlaySources(v: unknown): Partial<Record<PanelSlot, OverlaySource>> {
  const out: Partial<Record<PanelSlot, OverlaySource>> = {};
  if (!v || typeof v !== 'object' || Array.isArray(v)) return out;
  for (const [k, raw] of Object.entries(v as Record<string, unknown>)) {
    if (!isSlot(k) || !raw || typeof raw !== 'object' || Array.isArray(raw)) continue;
    const o = raw as Record<string, unknown>;
    if (typeof o.panel !== 'string' || !ID.test(o.panel)) continue;
    out[k] = {
      name: cleanText(o.name, 40)?.text ?? 'Panel overlay',
      panel: o.panel,
      look: typeof o.look === 'string' && ID.test(o.look) ? o.look : 'hud',
      w: int(o.w, OVERLAY_W, 480),
      h: int(o.h, OVERLAY_H, 360),
      crime_stat: o.crime_stat === true,
      ...(o.teammates === true ? { teammates: true } : {}),
    };
  }
  return out;
}

/** The first free slot, or null with all eight taken. */
export function freeSlot(s: Partial<Record<PanelSlot, OverlaySource>>): PanelSlot | null {
  return PANEL_SLOTS.find((k) => !s[k]) ?? null;
}

/** The URL OBS opens (the overlay server on this PC). */
export function panelOverlayUrl(port: number, slot: PanelSlot): string {
  return `http://127.0.0.1:${port}/p/${slot}`;
}

/** A panel's size on an overlay at first: its page size at 40 px a cell, within the ranges. */
export function defaultOverlaySize(size: readonly [number, number]): { w: number; h: number } {
  const c = (v: number, [lo, hi]: readonly [number, number]) => Math.max(lo, Math.min(hi, Math.round(v)));
  return { w: c(size[0] * 60, OVERLAY_W), h: c(size[1] * 60, OVERLAY_H) };
}
