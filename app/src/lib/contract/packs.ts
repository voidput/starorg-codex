/**
 * Content packs in contract form (app/src-tauri/src/contract/packs.rs;
 * docs/plans/specs/v2-content-packs.md): data-only add-ons from a folder or a `.codexpack`
 * file, listed in Settings -> Add-ons -> Packs. Re-exported by types.ts.
 *
 * A pack has no capabilities: nothing in it runs. Add shows a preview of exactly what the pack
 * holds before anything is written (`packs_preview_*`, then `packs_install` with the token).
 * Looks and panels are handed to the designer as JSON text (`packs_documents`); its parsers
 * check them when one is opened.
 */
import { call } from './client';

/** `mfd`: the word pack files use for a screen; the window never shows it. `overlay`: a whole stream overlay. */
export type PackKind = 'sounds' | 'look' | 'panel' | 'mfd' | 'overlay';
export type PackOrigin = 'file' | 'folder';
export type PackExportSource = 'own' | 'voice';

export interface PackInfo {
  id: string;
  name: string;
  pack_version: string;
  author: string | null;
  license: string | null;
  about: string | null;
  /** `tones` or `voice`. */
  sounds_kind: string;
  /** An older sound pack folder (no `format` in its pack.json). */
  legacy: boolean;
}

export interface PackSound {
  alert: string;
  /** `wav`, `ogg` or `mp3`, from the content. */
  format: string;
  bytes: number;
  duration_ms: number;
  sha256: string;
}

export interface PackDoc {
  kind: PackKind;
  file: string;
  name: string;
  bytes: number;
  sha256: string;
  /** Given at install (never the pack's own); null in a preview. */
  id: string | null;
}

export interface PackSkip {
  file: string;
  reason: string;
}

export interface PackView {
  info: PackInfo;
  /** null: a folder in packs/dev ("local"). */
  origin: PackOrigin | null;
  local: boolean;
  kinds: PackKind[];
  kinds_on: PackKind[];
  sounds: PackSound[];
  docs: PackDoc[];
  skipped: PackSkip[];
  has_icon: boolean;
  has_license: boolean;
}

/** The state of the list itself (`packs/installed.json`). */
export interface PacksIndex {
  /** `partial`: some entries do not read (kept as they are, not listed). `damaged`: the file does not read; nothing is written over it. */
  state: 'ok' | 'partial' | 'damaged';
  unread: number;
  /** Lists put aside in `packs/` (file names), oldest first. */
  copies: string[];
}

export interface PacksStatus {
  index: PacksIndex;
  packs: PackView[];
  dev: PackView[];
  /** Dev folders that could not be read: `file` is the folder's name. */
  dev_errors: PackSkip[];
}

export interface PackPreview {
  token: string;
  origin: PackOrigin;
  pack: PackView;
  unknown_kinds: string[];
  bytes: number;
  /** Version of this id installed now (installing then replaces it, after a confirm). */
  installed: string | null;
  /** The very same pack is installed. */
  same: boolean;
  /** Plain sentences: sound settings that name this id already, and what they do once it is added. */
  named_by: string[];
}

export interface PackPreviewRef {
  token: string;
}

export interface PackInstallRequest {
  token: string;
  replace: boolean;
}

export interface PackRef {
  id: string;
}

export interface PackKindRequest {
  id: string;
  kind: PackKind;
  on: boolean;
}

export interface PackRemovePlan {
  id: string;
  name: string;
  version: string;
  sounds: number;
  looks: number;
  panels: number;
  screens: number;
  overlays: number;
  /** Plain sentences; empty: nothing dangles. */
  dangling: string[];
}

export interface PackSoundRef {
  pack: string;
  alert: string;
  /** The preview's token, for a sound of the pack being previewed. */
  preview: string | null;
}

export interface PackSoundData {
  pack: string;
  alert: string;
  mime: string;
  /** Base64. */
  data: string;
}

export interface PackDocumentsRequest {
  kind: PackKind;
  /** The preview's token: the previewed pack's looks or panels only (their `id` is the file's name). */
  preview: string | null;
}

/** For the designer: `text` is the pack's file as it came; parse it with the designer's parser. */
export interface PackDocument {
  /** The pack's id; a plugin's where `plugin` is set. */
  pack: string;
  /** A plugin's is the app's own name for it. */
  pack_name: string;
  id: string;
  kind: PackKind;
  name: string;
  text: string;
  local: boolean;
  /** From an installed plugin's package, not a content pack. */
  plugin: boolean;
  /** The pack's licence as it says; null: none given. */
  license: string | null;
}

export interface PackExportSound {
  alert: string;
  label: string;
  source: PackExportSource;
  file: string | null;
  pack: string | null;
  name: string;
  ticked: boolean;
}

export interface PackExportOptions {
  sounds: PackExportSound[];
  unused_own: number;
}

export interface PackExportPick {
  alert: string;
  source: PackExportSource;
  file: string | null;
  pack: string | null;
  /** A voice line's bytes (base64), from the window's bundled file. */
  data: string | null;
}

export interface PackExportRequest {
  id: string;
  name: string;
  /** The pack's version, like `1.0.0`. */
  version: string;
  author: string;
  license: string;
  about: string;
  sounds: PackExportPick[];
  /** The user's own looks and panels ticked, as the designer's sharing writes them (no id). */
  docs: PackExportDoc[];
}

export interface PackExportDoc {
  kind: 'look' | 'panel' | 'mfd' | 'overlay';
  text: string;
}

export interface PackExported {
  file_name: string;
  bytes: number;
  sounds: number;
  looks: number;
  panels: number;
  screens: number;
  overlays: number;
}

/** Event: a window added, removed or switched a pack (no payload; read `packs_documents` again). */
export const PACKS_EVENT = 'packs';

export interface PacksCommandMap {
  packs_list: [Record<string, never>, PacksStatus];
  packs_preview_file: [Record<string, never>, PackPreview | null];
  packs_preview_folder: [Record<string, never>, PackPreview | null];
  packs_cancel_preview: [{ req: PackPreviewRef }, null];
  packs_install: [{ req: PackInstallRequest }, PacksStatus];
  packs_remove_plan: [{ req: PackRef }, PackRemovePlan];
  packs_remove: [{ req: PackRef }, PacksStatus];
  packs_set_kind: [{ req: PackKindRequest }, PacksStatus];
  packs_start_clean: [Record<string, never>, PacksStatus];
  packs_sound_data: [{ req: PackSoundRef }, PackSoundData];
  packs_documents: [{ req: PackDocumentsRequest }, PackDocument[]];
  packs_export_options: [Record<string, never>, PackExportOptions];
  packs_export: [{ req: PackExportRequest }, PackExported | null];
}

/** Same order as `PACKS_COMMAND_NAMES` in contract/packs.rs (a Rust test compares them). */
export const PACKS_COMMANDS = [
  'packs_list',
  'packs_preview_file',
  'packs_preview_folder',
  'packs_cancel_preview',
  'packs_install',
  'packs_remove_plan',
  'packs_remove',
  'packs_set_kind',
  'packs_start_clean',
  'packs_sound_data',
  'packs_documents',
  'packs_export_options',
  'packs_export',
] as const satisfies readonly (keyof PacksCommandMap)[];

const none = {} as Record<string, never>;

export const packsApi = {
  list: () => call('packs_list', none),
  /** Native open dialog, then the pack is read and checked; null when cancelled. Writes nothing. */
  previewFile: () => call('packs_preview_file', none),
  previewFolder: () => call('packs_preview_folder', none),
  cancelPreview: (token: string) => call('packs_cancel_preview', { req: { token } }),
  /** Installs the previewed copy. `needs-decision` when the id is installed and `replace` is false. */
  install: (token: string, replace: boolean) => call('packs_install', { req: { token, replace } }),
  removePlan: (id: string) => call('packs_remove_plan', { req: { id } }),
  remove: (id: string) => call('packs_remove', { req: { id } }),
  setKind: (id: string, kind: PackKind, on: boolean) => call('packs_set_kind', { req: { id, kind, on } }),
  soundData: (pack: string, alert: string, preview: string | null) => call('packs_sound_data', { req: { pack, alert, preview } }),
  /** A new list where the one on disk does not read: that file is kept under another name, no pack folder is deleted. */
  startClean: () => call('packs_start_clean', none),
  /** The designer's hand-off: looks or panels of every pack with that kind on, as JSON text; with a preview's token, of the pack being previewed. */
  documents: (kind: PackKind, preview: string | null = null) => call('packs_documents', { req: { kind, preview } }),
  exportOptions: () => call('packs_export_options', none),
  /** Builds the pack, then a native save dialog; null when cancelled. */
  export: (req: PackExportRequest) => call('packs_export', { req }),
};
