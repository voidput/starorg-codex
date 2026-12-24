/**
 * The Mining tab's signature lookup, kept while the app runs (nothing is stored): the number asked
 * last and the ones before it, so leaving the screen and coming back shows the same answer.
 */
import { pushRecent } from '@/lib/mining';

class MiningScanState {
  asked = $state<number | null>(null);
  recent = $state.raw<number[]>([]);

  ask(n: number) {
    this.asked = n;
    this.recent = pushRecent(this.recent, n);
  }
}

export const miningScan = new MiningScanState();
