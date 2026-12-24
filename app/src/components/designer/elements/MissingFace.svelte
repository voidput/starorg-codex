<script lang="ts">
  /**
   * The one drawing of a value that is not there (docs/plans/specs/v2-panel-designer.md 3.1): NO
   * DATA, NO SHIP, N/A, an id this build lacks ("Needs a newer version"), an identity signal
   * ("Not shown here"), a signal of the wrong kind for the element (N/A, the reason in its
   * title). Words, a dashed edge and the muted colour; never a blank or a zero.
   */
  import { MISSING_WORD, type MissingReading } from '@/lib/designer/values';

  let { r, wrong = false, compact = false }: { r: MissingReading; wrong?: boolean; compact?: boolean } = $props();
  const word = $derived(wrong ? 'N/A' : MISSING_WORD[r.t]);
  const why = $derived(
    wrong
      ? 'This element cannot draw a signal of this kind'
      : r.t === 'no_data'
        ? 'No data from the game now'
        : r.t === 'no_ship'
          ? 'Not in a ship'
          : r.t === 'na'
            ? 'This ship or build does not have it'
            : r.t === 'unknown_signal'
              ? 'This signal is not in this version of the app'
              : r.t === 'no_watch'
                ? 'Set this watch up in Settings, Live telemetry, Game log watches'
              : r.t === 'identity'
                ? 'Names and the wallet are never shown in a panel'
                : 'Not a value this version can read',
  );
</script>

<span class="cp-missing" data-missing={wrong ? 'wrong_kind' : r.t} data-compact={compact || undefined} title={why}>{word}</span>
