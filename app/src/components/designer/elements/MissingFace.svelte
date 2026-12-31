<script lang="ts">
  /**
   * The one drawing of a value that is not there (docs/plans/specs/v2-panel-designer.md 3.1): NO
   * DATA, NO SHIP, N/A, an id this build lacks ("Needs a newer version"), an identity signal
   * ("Not shown here"), a signal of the wrong kind for the element (N/A, the reason in its
   * title). Words, a dashed edge and the muted colour; never a blank or a zero.
   */
  import { MISSING_WORD, type MissingReading } from '@/lib/designer/values';

  let { r, wrong = false, compact = false }: { r: MissingReading; wrong?: boolean; compact?: boolean } = $props();
  /** Not there now: a dash in the tile; the panel says why once, beside its title (PanelBody). */
  const dash = $derived(!wrong && (r.t === 'no_data' || r.t === 'no_ship' || r.t === 'na' || r.t === 'alert_off' || r.t === 'needs_log' || r.t === 'needs_missions' || r.t === 'hidden' || r.t === 'hidden_here'));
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
                ? 'Set this watch up in Settings > Add-ons > Live telemetry > Game log watches'
              : r.t === 'alert_off'
                ? 'This alert is switched off in Settings > Add-ons > Live telemetry > Alerts and sounds'
              : r.t === 'needs_log'
                ? 'Turn on "Read Game.log events" in Settings > Add-ons > Live telemetry'
              : r.t === 'needs_missions'
                ? 'Turn on "Read Game.log events" and "Missions" in Settings > Add-ons > Live telemetry'
              : r.t === 'identity'
                ? 'Names and the wallet are never shown in a panel'
              : r.t === 'no_plugin'
                ? 'No installed plugin of this app has this value. Settings > Add-ons > Plugins'
              : r.t === 'plugin_off'
                ? 'The plugin this value is from does not run now. Settings > Add-ons > Plugins'
              : r.t === 'plugin_old'
                ? 'The plugin has not said a new value for a while'
              : r.t === 'not_here'
                ? "This value stays in the app's own windows on this PC"
              : r.t === 'hidden_here'
                ? 'Place and destination are switched off for this window: "Place and destination", under Cockpits > Display settings or above the open cockpit'
              : r.t === 'hidden'
                ? 'Turn on Navigation, then show your position on this screen, in Settings > Add-ons > Plugins > Navigation'
                : 'Not a value this version can read',
  );
</script>

<span class="cp-missing" data-missing={wrong ? 'wrong_kind' : r.t} data-compact={compact || undefined} data-dash={dash || undefined} title={why}>{#if dash}<span aria-hidden="true">{'\u2013'}</span><span class="cp-sr">{word}</span>{:else}{word}{/if}</span>
