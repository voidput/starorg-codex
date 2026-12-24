/**
 * Joystick slots in the in-browser mock. No JSON import here, so node can load it.
 *
 * `&joysticks=<scene>` turns the plugin on and shows one state of the page, from the Rust samples
 * (`SCENES` in mock_joysticks.rs): none, same, moved, ring, followed, bindsmoved, strays, justmoved,
 * closed, twins, fewbinds, unclear, missing, unplugged, duplicate, new, nofile, badfile, profiles, nolog,
 * nosticks, oldlog. `&joysticks=off`, and no value: the plugin is off. A save shows `same`.
 */
import type { JoystickSlots } from './joysticks';

export function createJoysticksMock(scenes: Record<string, JoystickSlots> | undefined, param: string | null, fail: (code: 'invalid' | 'stale', message: string) => never) {
  let on = param !== null && param !== 'off';
  let scene = scenes?.[param ?? ''] ? param! : 'none';
  const now = (): JoystickSlots => {
    const v = scenes?.[scene];
    if (!on || !v) return fail('invalid', 'Joystick slots is off.');
    return structuredClone(v);
  };
  return {
    get: () => on,
    set: (v: boolean) => void (on = v),
    handlers: {
      joystick_slots: ({ req }: { req: { channel: JoystickSlots['channel'] } }): JoystickSlots => ({ ...now(), channel: req.channel }),
      joystick_slots_save: ({ req }: { req: { channel: JoystickSlots['channel']; stamp: string } }): JoystickSlots => {
        if (now().stamp !== req.stamp) return fail('stale', 'The order changed since this page read it. Look at it again, then save.');
        scene = 'same';
        return { ...now(), channel: req.channel };
      },
    },
  };
}
