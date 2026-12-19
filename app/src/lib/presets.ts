/**
 * A preset picked on the Enhancements screen (spec patch-repos, Settings and storage: "Presets
 * carry no patch switches"). The preset's profile replaces the draft's settings, but both
 * per-patch lists stay as the person set them: `patches_disabled` and `patches_enabled` (the
 * opt-in repo patches switched on). The backend drops an empty list when it saves, so a preset
 * that came with an empty one would switch those patches off. Where the component name tags go
 * (before or after the name, asked in setup) stays too: it is not part of a preset, and the
 * backend leaves it out when it says which preset a profile equals. Types only, so
 * `node --test` loads it (tests/presets.test.ts).
 */
import type { Profile } from './contract/types';

export function withPreset(preset: Profile, draft: Profile | null | undefined): Profile {
  const placement = draft?.tags?.components?.placement;
  return {
    ...preset,
    tags: placement ? { ...preset.tags, components: { ...preset.tags.components, placement } } : preset.tags,
    patches_disabled: Array.isArray(draft?.patches_disabled) ? [...draft.patches_disabled] : [],
    patches_enabled: Array.isArray(draft?.patches_enabled) ? [...draft.patches_enabled] : [],
  };
}
