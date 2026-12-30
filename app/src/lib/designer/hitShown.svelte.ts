/** Whether a hit's lost part is on screen: from each new flash (`n`, DamageView) for `HIT_SHOWN_MS`, so it goes by itself also where nothing fades. */
import { HIT_SHOWN_MS } from './hitPart';

export function hitShown(n: () => number): { readonly on: boolean } {
  let on = $state(false);
  $effect.pre(() => {
    if (!n()) return;
    on = true;
    const t = setTimeout(() => (on = false), HIT_SHOWN_MS);
    return () => clearTimeout(t);
  });
  return {
    get on() {
      return on;
    },
  };
}
