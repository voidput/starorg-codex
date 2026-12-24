/**
 * Content packs in the in-browser mock. No JSON import here, so node can load it.
 *
 * By default no pack is installed (the Rust sample `packs_list_empty`). `&packs=demo`: the Rust
 * sample `packs_list` (one installed pack, one local folder and one that does not read). "Add
 * from a file" and "Add from a folder" preview the Rust sample pack; Install, the kind
 * switches, Remove and Export change the demo's state as the app would (an installed id needs
 * `replace`, the same pack again is refused, a used preview token is stale).
 */
import type * as T from './types';

export interface PacksSamples {
  empty: T.PacksStatus;
  demo: T.PacksStatus;
  preview: T.PackPreview | null;
  soundData: T.PackSoundData;
  documents: T.PackDocument[];
  exportOptions: T.PackExportOptions;
}

export function createPacksMock(s: PacksSamples, fail: (code: T.ErrorCode, message: string) => never, demo: boolean) {
  let st: T.PacksStatus = structuredClone(demo ? s.demo : s.empty);
  const tokens = new Map<string, T.PackPreview>();
  let n = 0;
  const now = (): T.PacksStatus => structuredClone(st);
  const pack = (id: string) => st.packs.find((p) => p.info.id === id) ?? fail('not-found', `No pack ${id}`);
  const preview = (origin: T.PackOrigin): T.PackPreview | null => {
    if (!s.preview) return null;
    const p = structuredClone(s.preview);
    p.token = `mock-preview-${++n}`;
    p.origin = origin;
    const have = st.packs.find((x) => x.info.id === p.pack.info.id);
    p.installed = have ? have.info.pack_version : null;
    p.same = !!have && have.info.pack_version === p.pack.info.pack_version;
    tokens.set(p.token, p);
    return p;
  };
  return {
    handlers: {
      packs_list: now,
      packs_preview_file: () => preview('file'),
      packs_preview_folder: () => preview('folder'),
      packs_cancel_preview: (a?: { req?: T.PackPreviewRef }) => {
        if (a?.req) tokens.delete(a.req.token);
        return null;
      },
      packs_install: (a?: { req?: T.PackInstallRequest }) => {
        const r = a?.req ?? fail('invalid', 'No request');
        const p = tokens.get(r.token) ?? fail('stale', 'That preview is gone; add the pack again.');
        if (p.same) fail('invalid', `${p.pack.info.name} ${p.pack.info.pack_version} is installed already.`);
        if (p.installed !== null && !r.replace) fail('needs-decision', `${p.pack.info.name} ${p.installed} is installed; adding ${p.pack.info.pack_version} replaces it.`);
        tokens.delete(r.token);
        const v: T.PackView = { ...structuredClone(p.pack), origin: p.origin, local: false };
        v.docs = v.docs.map((d) => ({ ...d, id: `mock${String(++n).padStart(12, '0')}` }));
        st = { ...st, packs: [...st.packs.filter((x) => x.info.id !== v.info.id), v] };
        return now();
      },
      packs_remove_plan: (a?: { req?: T.PackRef }) => {
        const p = pack(a?.req?.id ?? '');
        return {
          id: p.info.id,
          name: p.info.name,
          version: p.info.pack_version,
          sounds: p.sounds.length,
          looks: p.docs.filter((d) => d.kind === 'look').length,
          panels: p.docs.filter((d) => d.kind === 'panel').length,
          dangling: [],
        } satisfies T.PackRemovePlan;
      },
      packs_remove: (a?: { req?: T.PackRef }) => {
        const p = pack(a?.req?.id ?? '');
        st = { ...st, packs: st.packs.filter((x) => x !== p) };
        return now();
      },
      packs_set_kind: (a?: { req?: T.PackKindRequest }) => {
        const r = a?.req ?? fail('invalid', 'No request');
        const p = pack(r.id);
        if (!p.kinds.includes(r.kind)) fail('not-found', `No pack ${r.id} with ${r.kind}`);
        p.kinds_on = p.kinds.filter((k) => (k === r.kind ? r.on : p.kinds_on.includes(k)));
        return now();
      },
      packs_sound_data: (a?: { req?: T.PackSoundRef }) => {
        const r = a?.req ?? fail('invalid', 'No request');
        return { ...s.soundData, pack: r.pack, alert: r.alert };
      },
      packs_documents: (a?: { req?: T.PackDocumentsRequest }) => {
        const kind = a?.req?.kind ?? 'look';
        const text = s.documents[0]?.text ?? '{}';
        return st.packs
          .filter((p) => p.kinds_on.includes(kind))
          .flatMap((p) => p.docs.filter((d) => d.kind === kind).map((d) => ({ pack: p.info.id, pack_name: p.info.name, id: d.id ?? '', kind, name: d.name, text, local: false })));
      },
      packs_export_options: () => structuredClone(s.exportOptions),
      packs_export: (a?: { req?: T.PackExportRequest }) => {
        const r = a?.req ?? fail('invalid', 'No request');
        if (!/^[a-z0-9][a-z0-9.-]{1,62}[a-z0-9]$/.test(r.id) || r.id.includes('..')) fail('invalid', 'The pack id must be 3 to 64 of a-z, 0-9, dot and dash, starting and ending with a letter or digit.');
        if (!r.name.trim()) fail('invalid', 'A name is needed.');
        if (!r.sounds.length) fail('invalid', 'Pick at least one sound.');
        return { file_name: `${r.id}.codexpack`, bytes: 1200 + 2400 * r.sounds.length, sounds: r.sounds.length } satisfies T.PackExported;
      },
    },
  };
}
