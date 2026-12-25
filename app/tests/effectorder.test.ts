// A component's `$effect.pre` runs while its script does. Reading a const, let or class declared
// further down throws then ("Cannot access ... before initialization") and the page never opens: the
// cockpit did that when it was opened with a ship already there, and every later page change failed.
// svelte-check and TypeScript do not see it, so this reads every component's script.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { parse } from 'svelte/compiler';

type Node = { type: string; start: number; end: number } & Record<string, any>;
const isNode = (v: unknown): v is Node => !!v && typeof (v as Node).type === 'string';

/** The names a pattern binds. */
function bound(p: Node | null, out: string[] = []): string[] {
  if (!p) return out;
  if (p.type === 'Identifier') out.push(p.name);
  else if (p.type === 'ObjectPattern') for (const x of p.properties) bound(x.type === 'Property' ? x.value : x.argument, out);
  else if (p.type === 'ArrayPattern') for (const x of p.elements) bound(x, out);
  else if (p.type === 'AssignmentPattern') bound(p.left, out);
  else if (p.type === 'RestElement') bound(p.argument, out);
  return out;
}

/** The names of the script a piece of code reads, those it binds itself left out. */
function reads(n: Node, hidden: ReadonlySet<string> = new Set(), out: Set<string> = new Set()): Set<string> {
  if (n.type.startsWith('TS') && !n.expression) return out;
  if (n.type === 'Identifier') return hidden.has(n.name) ? out : out.add(n.name);
  let own = hidden;
  const hide = (names: string[]) => names.length && (own = new Set([...own, ...names]));
  if (/Function/.test(n.type)) hide(n.params.flatMap((p: Node) => bound(p)));
  if (n.type === 'BlockStatement') hide(n.body.flatMap((s: Node) => (s.type === 'VariableDeclaration' ? s.declarations.flatMap((d: Node) => bound(d.id)) : s.type === 'FunctionDeclaration' ? [s.id.name] : [])));
  if (/^For(Of|In)?Statement$/.test(n.type)) hide([n.left, n.init].filter((s) => s?.type === 'VariableDeclaration').flatMap((s) => s.declarations.flatMap((d: Node) => bound(d.id))));
  if (n.type === 'CatchClause') hide(bound(n.param));
  for (const [k, v] of Object.entries(n)) {
    if (k === 'typeAnnotation' || k === 'returnType' || k === 'loc') continue;
    if ((k === 'property' || k === 'key') && !n.computed) continue;
    for (const c of Array.isArray(v) ? v : [v]) if (isNode(c)) reads(c, own, out);
  }
  return out;
}

/** "name read by the effect on line n, declared on line m", for each one read too early. */
function tooEarly(source: string): string[] {
  const script = (parse(source, { modern: true }) as any).instance?.content as Node | undefined;
  if (!script) return [];
  const line = (at: number) => source.slice(0, at).split('\n').length;
  // Where each name is ready (0: hoisted), and the names what it holds reads in turn.
  const names = new Map<string, { ready: number; reads: Set<string> }>();
  for (const s of script.body as Node[]) {
    if (s.type === 'FunctionDeclaration') names.set(s.id.name, { ready: 0, reads: reads(s) });
    if (s.type === 'ClassDeclaration') names.set(s.id.name, { ready: s.end, reads: new Set() });
    if (s.type === 'VariableDeclaration') for (const d of s.declarations) for (const name of bound(d.id)) names.set(name, { ready: d.end, reads: d.init ? reads(d.init) : new Set() });
  }
  const found: string[] = [];
  for (const s of script.body as Node[]) {
    const c = s.type === 'ExpressionStatement' ? s.expression : null;
    if (c?.type !== 'CallExpression' || c.callee.type !== 'MemberExpression' || c.callee.object.name !== '$effect' || c.callee.property.name !== 'pre') continue;
    const seen = new Set<string>();
    const next = [...reads(c.arguments[0])];
    while (next.length) {
      const name = next.pop()!;
      const n = names.get(name);
      if (!n || seen.has(name)) continue;
      seen.add(name);
      if (n.ready > s.start) found.push(`${name} read by the effect on line ${line(s.start)}, declared on line ${line(n.ready)}`);
      next.push(...n.reads);
    }
  }
  return found;
}

test('no $effect.pre reads what its component declares further down', () => {
  const src = new URL('../src/', import.meta.url);
  const files = (readdirSync(src, { recursive: true }) as string[]).filter((f) => f.endsWith('.svelte'));
  assert.ok(files.length > 100);
  let effects = 0;
  for (const f of files) {
    const text = readFileSync(new URL(f, src), 'utf8');
    if (!text.includes('$effect.pre(')) continue;
    effects++;
    assert.deepEqual(tooEarly(text), [], f);
  }
  assert.ok(effects > 0);
});

test('the check finds the mistake: straight, through a derived value and through a function', () => {
  const of = (body: string) => tooEarly(`<script lang="ts">\n${body}\n</script>`);
  assert.equal(of('let { a }: { a: number } = $props();\n$effect.pre(() => { if (!a || late) return; });\nconst late = $derived(a > 1);').length, 1);
  assert.equal(of('const early = $derived(late + 1);\n$effect.pre(() => { early; });\nconst late = $state(1);').length, 1);
  assert.equal(of('$effect.pre(() => { go(); });\nfunction go() { return late; }\nlet late = $state(1);').length, 1);
  assert.deepEqual(of('const late = 1;\n$effect.pre(() => { late; });'), []);
  assert.deepEqual(of('$effect.pre(() => { const late = 1; o.late; use(late); });\nconst late = 1;'), []);
});
