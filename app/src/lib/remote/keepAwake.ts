/**
 * "Keep screen on" of the paired page (a phone or tablet used as a cockpit). Two ways, the
 * first that works:
 * - the browser's Screen Wake Lock, which exists only on a secure page (https, localhost);
 * - a tiny silent video that loops out of sight: the paired page is plain http on the home
 *   network, where the wake lock is missing, and a playing video keeps most phones awake.
 * Both need a tap (the button). The choice is kept (localStorage), and a kept "on" starts again
 * with the first tap anywhere after the page loads. A page that was hidden starts again when it
 * is seen.
 */

/** 10 s of a black 16×16 picture with a silent sound track (H.264 + AAC, 3 KB). */
export const SILENT_VIDEO = 'data:video/mp4;base64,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';

export const KEEP_AWAKE_KEY = 'starorg.remote.keepAwake';
/** The note when neither way worked (never thrown). */
export const KEEP_AWAKE_FAILED = 'This browser did not keep the screen on.';

export type AwakeHow = 'off' | 'lock' | 'video';

export interface AwakeButton {
  label: string;
  pressed: boolean;
}
export const keepAwakeButton = (how: AwakeHow): AwakeButton => (how === 'off' ? { label: 'Keep screen on', pressed: false } : { label: 'Screen stays on', pressed: true });

interface LockLike {
  release(): Promise<void>;
}
export interface VideoLike {
  play(): Promise<void> | void;
  pause(): void;
  remove?(): void;
}
/** What the page gives: the wake lock where there is one, and how to make the hidden video. */
export interface AwakeEnv {
  wakeLock?: { request(type: 'screen'): Promise<LockLike> } | null;
  video(): VideoLike;
}

/** Holds the screen awake; `how` says by which way, 'off' when it is not held. */
export class KeepAwake {
  how: AwakeHow = 'off';
  #lock: LockLike | null = null;
  #video: VideoLike | null = null;
  #env: AwakeEnv;
  constructor(env: AwakeEnv) {
    this.#env = env;
  }

  /** From a tap. True when the screen is held now. */
  async start(): Promise<boolean> {
    await this.stop();
    try {
      if (this.#env.wakeLock) {
        this.#lock = await this.#env.wakeLock.request('screen');
        this.how = 'lock';
        return true;
      }
    } catch {
      // Refused (battery saver, not allowed): the video is tried next.
    }
    try {
      const v = this.#env.video();
      await v.play();
      this.#video = v;
      this.how = 'video';
      return true;
    } catch {
      return false;
    }
  }

  async stop(): Promise<void> {
    const lock = this.#lock;
    const video = this.#video;
    this.#lock = null;
    this.#video = null;
    this.how = 'off';
    try {
      await lock?.release();
    } catch {
      // Already released by the browser (the page was hidden).
    }
    try {
      video?.pause();
      video?.remove?.();
    } catch {
      // Nothing to stop.
    }
  }
}

/** The hidden looping video of a real page. */
export function hiddenVideo(doc: Document): VideoLike {
  const v = doc.createElement('video');
  v.setAttribute('playsinline', '');
  v.setAttribute('aria-hidden', 'true');
  v.setAttribute('title', 'Keep screen on');
  v.loop = true;
  v.src = SILENT_VIDEO;
  v.style.cssText = 'position:fixed;left:0;top:0;width:1px;height:1px;opacity:0.01;pointer-events:none';
  doc.body.appendChild(v);
  return v;
}

export function readKeepAwake(store: Pick<Storage, 'getItem'> | null): boolean {
  try {
    return store?.getItem(KEEP_AWAKE_KEY) === '1';
  } catch {
    return false;
  }
}
export function writeKeepAwake(store: Pick<Storage, 'setItem' | 'removeItem'> | null, on: boolean): void {
  try {
    if (on) store?.setItem(KEEP_AWAKE_KEY, '1');
    else store?.removeItem(KEEP_AWAKE_KEY);
  } catch {
    // Private mode: the choice lasts for this page only.
  }
}
