/**
 * What this app last sent for a switch the game does not report (`control.sent.*`, kept in Rust:
 * `starorg-telemetry` `sent.rs`), in words. It is never what is so: every place that shows it says
 * "Last sent", and no key or lamp is lit for it. Pure.
 */
export const isSentId = (id: string): boolean => id.startsWith('control.sent.');

export const SENT_WORDS = 'Last sent: ';
/** In a narrow key. */
export const SENT_SHORT = 'Sent: ';
export const SENT_NONE = 'Nothing sent';

/** "OPEN" -> "Last sent: open"; the key for nothing yet has words of its own. */
export const sentWords = (state: string): string => (state === 'NONE' ? SENT_NONE : `${SENT_WORDS}${state.toLowerCase()}`);
