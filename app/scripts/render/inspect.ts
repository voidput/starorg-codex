/**
 * What a drawn sheet gets wrong, measured in the page: words cut off, type too small to read,
 * two words over each other, a value outside its panel, a touch button under 44 px. Dev only.
 */
export interface Finding {
  tile: string;
  panel: string;
  what: 'cut' | 'small' | 'over' | 'outside' | 'button' | 'dropped' | 'covered';
  text: string;
  detail: string;
}

/** Smallest type at the screen's own size, CSS px: a hand-held one is read from closer. */
const minPx = (tile: string) => (tile.startsWith('phone') ? 9.5 : 11);
const WORDS = '.cp-title, .cp-label, .cp-value, .cp-lamp-word, .cp-missing, .cp-tone-word, .cp-mark, .cp-text, .cp-tape-label, .cp-empty, .cp-kf-label, .cp-kf-word, .cp-kf-sub, .cp-banner-text, .cp-step-word, .cp-dial-number, .cp-chart-text, .cp-face-text, .ab-text > span';

function shown(e: Element): boolean {
  const s = getComputedStyle(e);
  return s.display !== 'none' && s.visibility !== 'hidden' && !e.closest('.cp-sr') && s.clip !== 'rect(0px, 0px, 0px, 0px)' && e.getClientRects().length > 0;
}

/** The words' own box, not their element's. */
function ink(e: Element): DOMRect {
  const walk = document.createTreeWalker(e, NodeFilter.SHOW_TEXT, (n) => (n.parentElement?.closest('.cp-sr') || !n.textContent?.trim() ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT));
  const r = document.createRange();
  let box: DOMRect | null = null;
  while (walk.nextNode()) {
    r.selectNodeContents(walk.currentNode);
    const b = r.getBoundingClientRect();
    if (!box) box = b;
    else {
      const [x, y] = [Math.min(box.left, b.left), Math.min(box.top, b.top)];
      box = new DOMRect(x, y, Math.max(box.right, b.right) - x, Math.max(box.bottom, b.bottom) - y);
    }
  }
  if (!box) return new DOMRect();
  // A line box is the face's full height, taller in some faces: the capitals are about 0.8 em.
  const zoom = box.height ? e.getBoundingClientRect().width / Math.max(1, (e as HTMLElement).offsetWidth) : 1;
  const tall = Math.min(box.height, parseFloat(getComputedStyle(e).fontSize) * 0.8 * zoom);
  return new DOMRect(box.left, box.top + (box.height - tall) / 2, box.width, tall);
}

/** The type of every word drawn, in the screen's own px, with how much larger that screen draws a look's type (`k`). For --sizes. */
export function sizes(root: Element): { tile: string; panel: string; cls: string; text: string; px: number; k: number }[] {
  return [...root.querySelectorAll<HTMLElement>('[data-tile]')].flatMap((tile) =>
    [...tile.querySelectorAll<HTMLElement>('.cp')].flatMap((cp) =>
      [...cp.querySelectorAll<HTMLElement>(WORDS)]
        .filter((e) => shown(e) && (e.textContent ?? '').trim())
        .map((e) => ({ tile: tile.dataset.tile!, panel: cp.querySelector('.cp-title')?.textContent ?? '', cls: (e.getAttribute('class') ?? '').split(' ')[0]!, text: (e.textContent ?? '').trim().slice(0, 24), px: Math.round(parseFloat(getComputedStyle(e).fontSize) * 10) / 10, k: Number(getComputedStyle(cp).getPropertyValue('--cp-k')) || 1 })),
    ),
  );
}

export function inspect(root: Element): Finding[] {
  const out: Finding[] = [];
  for (const tile of root.querySelectorAll<HTMLElement>('[data-tile]')) {
    const name = tile.dataset.tile!;
    const zoom = tile.getBoundingClientRect().width / tile.offsetWidth;
    // A warning line lies over titles only: no value, word or key of another panel under it.
    for (const line of tile.querySelectorAll<HTMLElement>('.dz-line > .cp')) {
      const l = line.getBoundingClientRect();
      for (const e of tile.querySelectorAll<HTMLElement>('.dz-cell:not(.dz-line) .cp-body')) {
        const r = e.getBoundingClientRect();
        if (r.bottom > l.top && r.top < l.bottom - 0.5) out.push({ tile: name, panel: e.closest('.cp')?.querySelector('.cp-title')?.textContent ?? '', what: 'covered', text: (line.querySelector('.cp-banner-text')?.textContent ?? '').trim(), detail: `${Math.round((l.bottom - r.top) / zoom)} px` });
      }
    }
    for (const cp of tile.querySelectorAll<HTMLElement>('.cp')) {
      const panel = cp.querySelector('.cp-title')?.textContent ?? '';
      const add = (what: Finding['what'], e: Element, detail: string) => out.push({ tile: name, panel, what, text: (e.textContent ?? '').trim().slice(0, 40), detail });
      const box = cp.getBoundingClientRect();
      const words = [...cp.querySelectorAll<HTMLElement>(WORDS)].filter((e) => shown(e) && (e.textContent ?? '').trim());
      for (const e of words) {
        const key = e.closest('.ab-btn')?.getBoundingClientRect();
        const own = ink(e);
        const cut = (e.scrollWidth > e.clientWidth + 1 && e.clientWidth > 0) || (!!key && (own.left < key.left || own.right > key.right));
        if (cut) add('cut', e, `${e.scrollWidth} px in ${e.clientWidth}`);
        const px = parseFloat(getComputedStyle(e).fontSize);
        // Drawn as a dash there (customPanel.css).
        if (px === 0 && e.classList.contains('cp-missing')) continue;
        // "NO DATA" in a cell made for a short figure: 9 px is still legible, and rare.
        if (px < (e.classList.contains('cp-missing') ? 9 : minPx(name)) - 0.05) add('small', e, `${Math.round(px * 10) / 10} px`);
        const r = ink(e);
        // A cut word's ink runs on under the clip: said once.
        if (!cut && (r.left < box.left - 1 || r.right > box.right + 1 || r.top < box.top - 1 || r.bottom > box.bottom + 1)) add('outside', e, '');
      }
      const leaves = words.filter((e) => e.scrollWidth <= e.clientWidth + 1 || e.clientWidth === 0).filter((e) => !words.some((o) => o !== e && e.contains(o))).map((e) => ({ e, r: ink(e) }));
      for (let i = 0; i < leaves.length; i++) {
        for (let j = i + 1; j < leaves.length; j++) {
          const [a, b] = [leaves[i]!, leaves[j]!];
          if (a.e.contains(b.e) || b.e.contains(a.e)) continue;
          const w = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
          const h = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
          // Line boxes are taller than their ink: a third of the smaller one is a real overlap.
          if (w > 2 * zoom && h > Math.min(a.r.height, b.r.height) * 0.34) add('over', a.e, `over "${(b.e.textContent ?? '').trim().slice(0, 24)}"`);
        }
      }
      // A lamp in a grid of lamps that shows its state and not its name: "OK" says nothing without what is OK.
      for (const lamp of cp.querySelectorAll<HTMLElement>('.cp-lamps .cp-lamp')) {
        const [label, word] = [lamp.querySelector<HTMLElement>(':scope > .cp-label'), lamp.querySelector<HTMLElement>(':scope > .cp-lamp-word')];
        if (label && word && shown(word) && !shown(label)) add('dropped', word, `the name "${(label.textContent ?? '').trim().slice(0, 24)}"`);
      }
      // A figure whose name gave way to it (data-unnamed: a readout, a dial drawn plain, a stepper's
      // value): "0.0" says nothing without what it counts.
      for (const r of cp.querySelectorAll<HTMLElement>('[data-unnamed]')) add('dropped', r, `the name "${r.dataset.unnamed!.slice(0, 24)}"`);
      if (tile.dataset.input === 'touch') {
        for (const b of cp.querySelectorAll<HTMLElement>('.ab-btn')) {
          // What shows of it: its cell clips a button that asks for more than it has.
          const r = b.getBoundingClientRect();
          const cell = b.closest('.cp-el')!.getBoundingClientRect();
          const w = Math.floor((Math.min(r.right, cell.right) - Math.max(r.left, cell.left)) / zoom + 0.1);
          const h = Math.floor((Math.min(r.bottom, cell.bottom) - Math.max(r.top, cell.top)) / zoom + 0.1);
          if (w < 44 || h < 44) add('button', b, `${w} by ${h} px`);
          if (r.bottom > box.bottom + 1 || r.right > box.right + 1) add('outside', b, 'button');
        }
      }
    }
  }
  return out;
}
