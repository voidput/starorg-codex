/**
 * Where a gauge counts as low, for the preset overlay's items and the panels' ship and shield parts.
 */
/** Low marks (as the glance bar's: lib/telemetry.ts gauge table). Health is 0..1 here. */
export const LOW = { hull: 0.3, shield: 0.1, hydrogen: 0.15, quantum_fuel: 0.15, health: 0.3, oxygen: 0.2 } as const;
