/**
 * Draws a draft or a design with sample values to a PNG for `design_picture`: the app's own
 * drawing in a place off the screen, cloned into an SVG with the app's CSS and the fonts it uses,
 * and that painted on a canvas. Never the screen, nothing loaded from anywhere else, no live
 * value. It runs in the app's window under its CSP as it is (`img-src data:`).
 */
import { mount, unmount } from 'svelte';
import PictureHost from '@/components/designer/PictureHost.svelte';
import { PICTURE_MAX_CHARS, type DesignPicture } from '@/lib/contract/designDrafts';
import { PictureError, cssForPicture, planPicture, type PicturePlan } from './picturePlan';
import { designer } from './store.svelte';
import { sampleValues } from './viewer';

const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
const SVG = 'http://www.w3.org/2000/svg';

function base64(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

const files = new Map<string, Promise<string>>();
/** One of the app's own font files as a data URL (kept: there are four). */
function fontData(url: string): Promise<string> {
  let f = files.get(url);
  if (!f) {
    f = fetch(url).then(async (r) => {
      if (!r.ok) throw new Error('font');
      return `data:font/woff2;base64,${base64(new Uint8Array(await r.arrayBuffer()))}`;
    });
    files.set(url, f);
    f.catch(() => files.delete(url));
  }
  return f;
}

const family = (s: string) => s.trim().replace(/^["']|["']$/g, '').toLowerCase();

/** The app's rules, and the font faces the drawing uses with their files inside. */
async function styles(root: HTMLElement): Promise<string> {
  const used = new Set<string>();
  for (const e of [root, ...root.querySelectorAll('*')]) for (const f of getComputedStyle(e).fontFamily.split(',')) used.add(family(f));
  let css = '';
  const faces: Promise<string>[] = [];
  for (const sheet of document.styleSheets) {
    for (const rule of sheet.cssRules) {
      if (!(rule instanceof CSSFontFaceRule)) {
        css += `${rule.cssText}\n`;
        continue;
      }
      const src = /url\(\s*["']?([^"')]+)["']?\s*\)/.exec(rule.style.getPropertyValue('src'))?.[1];
      if (!src || !used.has(family(rule.style.getPropertyValue('font-family')))) continue;
      const url = new URL(src, sheet.href ?? document.baseURI);
      if (url.origin !== location.origin) continue;
      const keep = ['font-family', 'font-style', 'font-weight'].map((k) => `${k}:${rule.style.getPropertyValue(k) || 'normal'}`).join(';');
      // Without the file it is drawn in the next font of its list.
      faces.push(fontData(url.href).then((d) => `@font-face{${keep};src:url(${d})}\n`, () => ''));
    }
  }
  return cssForPicture(css) + (await Promise.all(faces)).join('');
}

async function paint(root: HTMLElement, plan: PicturePlan): Promise<string> {
  const svg = document.createElementNS(SVG, 'svg');
  // At its own size, and only the finished picture is made smaller: WebKit scales an SVG's text but
  // not the boxes around it (a `viewBox` or a `transform` over HTML cuts and shifts them).
  svg.setAttribute('width', String(plan.w));
  svg.setAttribute('height', String(plan.h));
  // The page's theme is on its root element, which the SVG's root stands in for.
  for (const a of document.documentElement.attributes) if (a.name === 'class' || a.name === 'style' || a.name.startsWith('data-')) svg.setAttribute(a.name, a.value);
  const style = document.createElementNS(SVG, 'style');
  style.textContent = `${await styles(root)}\n*,*::before,*::after{animation:none!important;transition:none!important}`;
  const box = document.createElementNS(SVG, 'foreignObject');
  box.setAttribute('width', String(plan.w));
  box.setAttribute('height', String(plan.h));
  // What the body gives everything in it.
  const body = document.createElement('div');
  const from = getComputedStyle(document.body);
  for (const k of ['font-family', 'font-size', 'color', 'font-feature-settings'] as const) body.style.setProperty(k, from.getPropertyValue(k));
  // As a factor again: the computed length would be the same for small and for large words.
  body.style.lineHeight = String(parseFloat(from.lineHeight) / parseFloat(from.fontSize) || 1.5);
  body.append(root.firstElementChild!.cloneNode(true));
  box.append(body);
  svg.append(style, box);
  const img = new Image();
  img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(svg))}`;
  await img.decode();
  // WebKit has the fonts inside ready a moment after the picture says it is.
  await wait(250);
  const c = document.createElement('canvas');
  const w = (c.width = Math.max(1, Math.round(plan.w * plan.scale)));
  const h = (c.height = Math.max(1, Math.round(plan.h * plan.scale)));
  const g = c.getContext('2d');
  if (!g) throw new Error('no canvas');
  g.imageSmoothingQuality = 'high';
  g.fillStyle = '#05070a';
  g.fillRect(0, 0, w, h);
  g.drawImage(img, 0, 0, w, h);
  const url = c.toDataURL('image/png');
  if (!url.startsWith('data:image/png;base64,')) throw new Error('not a PNG');
  return url.slice('data:image/png;base64,'.length);
}

/** The picture as base64. Throws `PictureError` with words for the assistant, or anything else. */
export async function drawPicture(p: DesignPicture): Promise<string> {
  const plan = planPicture(p, designer.panels, designer.looks);
  // A hidden window lays nothing out: the drawing would come out empty.
  if (document.visibilityState === 'hidden') throw new PictureError('the window of StarOrg Codex is closed to the tray or minimized: ask the player to open it');
  const root = document.createElement('div');
  root.setAttribute('aria-hidden', 'true');
  root.inert = true;
  root.style.cssText = `position:fixed;left:-20000px;top:0;width:${plan.w}px;height:${plan.h}px;pointer-events:none;contain:strict`;
  document.body.append(root);
  const app = mount(PictureHost, { target: root, props: { plan, sample: sampleValues('ship', 40) } });
  try {
    await Promise.race([document.fonts.ready, wait(1500)]);
    // Sizes are measured and words fitted to them.
    await wait(350);
    const png = await paint(root, plan);
    if (png.length > PICTURE_MAX_CHARS) throw new PictureError('the picture came out too large: ask for a smaller width');
    return png;
  } finally {
    await unmount(app);
    root.remove();
  }
}
