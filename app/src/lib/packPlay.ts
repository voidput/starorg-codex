/**
 * The Play button of a pack's sound (Settings -> Add-ons): the bytes by pack and alert id from
 * `packs_sound_data`, decoded, capped and stopped by the same code as an own sound file
 * (`playPackSound` in alertSound.ts). Keyed by the sound's SHA-256, so a newer copy of a pack
 * never plays an older decode.
 */
import { ensureRunning, playPackSound } from './alertSound';
import { packsApi } from './contract/packs';
import { fromBase64 } from './packs';

/** Plays once at a fixed, moderate gain; rejects when it cannot play. */
export async function playPack(pack: string, alert: string, sha256: string, preview: string | null): Promise<number> {
  if (!(await ensureRunning())) throw new Error('Sound cannot play in this window yet.');
  return playPackSound(`pack:${sha256}`, async () => fromBase64((await packsApi.soundData(pack, alert, preview)).data), 0.8);
}
