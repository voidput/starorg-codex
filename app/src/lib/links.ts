/**
 * Support and donation links (Discord, Buy me a coffee, Patreon) (Footer, About), and the Microsoft
 * Store's Downloads and updates page (Store build). The webview has no opener permission: it names
 * an allowlisted link and Rust opens the fixed URL (`open_link`, contract/types.rs). The URLs
 * here are for display only.
 */
import { api, toContractError } from '@/lib/contract/client';
import type * as T from '@/lib/contract/types';
import { toast } from '@/lib/stores/toast.svelte';

/**
 * The community repository of designs (packs with screens, looks, panels and sounds). Empty until
 * it is public: then nothing in the app names it. The same as `DESIGNS_REPO_URL` in
 * contract/types.rs, which is what opens (a test compares them).
 */
export const DESIGNS_REPO_URL: string = '';

export const LINKS: Record<T.ExternalLink, { label: string; short: string; url: string; title: string }> = {
  support: { label: 'Support', short: 'Support', url: 'https://discord.gg/GCkYhbFYNq', title: 'Support on Discord (opens your browser)' },
  donate: { label: 'Buy me a coffee', short: 'Coffee', url: 'https://buymeacoffee.com/zedwil', title: 'Buy me a coffee (opens your browser)' },
  patreon: { label: 'Patreon', short: 'Patreon', url: 'https://www.patreon.com/cw/StarOrgTools', title: 'StarOrg Tools on Patreon (opens your browser)' },
  uex: { label: 'UEX Corp', short: 'UEX', url: 'https://uexcorp.space', title: 'UEX Corp: sign in, then My Apps for a token (opens your browser)' },
  'store-updates': { label: 'Microsoft Store', short: 'Store', url: 'ms-windows-store://downloadsandupdates', title: 'Downloads and updates in the Microsoft Store app' },
  designs: { label: 'Community designs', short: 'Designs', url: DESIGNS_REPO_URL, title: 'Designs made by players, on GitHub (opens your browser)' },
  'plugin-blocks': { label: 'Stopped plugins', short: 'Stopped', url: 'https://github.com/voidput/starorg-codex/blob/main/docs/plugin-blocks.md', title: 'What StarOrg stopped and why, on GitHub (opens your browser)' },
  'relay-releases': { label: 'Telemetry relay versions', short: 'Versions', url: 'https://github.com/voidput/starorg-codex-relay/releases', title: 'The versions of the Telemetry relay plugin and their notes, on GitHub (opens your browser)' },
};

export async function openLink(link: T.ExternalLink): Promise<void> {
  try {
    await api.openLink(link);
  } catch (e) {
    toast('error', `Could not open ${LINKS[link].label}`, `${toContractError(e).message} The link is ${LINKS[link].url}`);
  }
}

/** A StarOrg Lab page on one record (lib/lab.ts), in the browser. */
export async function openLab(channel: string, target: T.LabTarget): Promise<void> {
  try {
    await api.openLab({ channel, target });
  } catch (e) {
    toast('error', 'Could not open StarOrg Lab', toContractError(e).message);
  }
}
