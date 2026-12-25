/** The page scripts/render-builtins.cjs photographs: it draws the tiles it is given and measures them. Dev only. */
import '../../src/app.css';
import '../../src/components/designer/designer.css';
import { mount, unmount } from 'svelte';
import Sheet from './Sheet.svelte';
import { inspect, sizes } from './inspect.ts';
import { plan, type Job } from './plan.ts';

let app: ReturnType<typeof mount> | null = null;
Object.assign(window, {
  /** What a request gives: its sheets, each a list of tiles. */
  planSheets: (job: Job) => plan(job),
  /** Draw one sheet; resolves once fonts and sizes have settled. */
  drawSheet: async (sheet: unknown) => {
    if (app) await unmount(app);
    const target = document.getElementById('sheet')!;
    target.textContent = '';
    app = mount(Sheet, { target, props: { sheet: sheet as never } });
    await document.fonts.ready;
    for (let i = 0; i < 4; i++) await new Promise((r) => requestAnimationFrame(r));
    const box = target.firstElementChild!.getBoundingClientRect();
    return { w: Math.ceil(box.width), h: Math.ceil(box.height), findings: inspect(target), sizes: sizes(target) };
  },
  ready: true,
});
