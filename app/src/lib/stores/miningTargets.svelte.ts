/**
 * Ore targets (lib/miningTargets.ts), per install and channel on this PC: the Blueprints plan
 * adds to them, Mining shows, filters and edits them. One shared state so both screens agree.
 */
import { addTargets, loadTargets, removeTarget, saveTargets, type MiningTarget, type TargetsStore } from '@/lib/miningTargets';

const storage = (): TargetsStore | null => {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
};

class MiningTargetsState {
  /** Targets read per scope (`install/channel`), edits included. */
  #by = $state<Record<string, MiningTarget[]>>({});

  of(scope: string): MiningTarget[] {
    if (!scope) return [];
    return this.#by[scope] ?? loadTargets(storage(), scope);
  }
  #set(scope: string, t: MiningTarget[]) {
    if (!scope) return;
    this.#by[scope] = t;
    saveTargets(storage(), scope, t);
  }
  add(scope: string, add: Omit<MiningTarget, 'key'>[]) {
    this.#set(scope, addTargets(this.of(scope), add));
  }
  remove(scope: string, key: string) {
    this.#set(scope, removeTarget(this.of(scope), key));
  }
  clear(scope: string) {
    this.#set(scope, []);
  }
}

export const miningTargets = new MiningTargetsState();
