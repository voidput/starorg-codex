<script lang="ts">
  /**
   * Plugins from a file in the Plugins list (docs/plans/specs/plugin-sandbox.md 22.15): installing
   * one, the rows of what is installed (`rows`, drawn by the list), and, folded, the makers whose
   * keys are trusted on this PC. Only in a build that takes them. A maker comes on the list with
   * their first plugin; adding a key by hand is for a file that does not bring it.
   */
  import type { Snippet } from 'svelte';
  import FileInput from '@lucide/svelte/icons/file-input';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Label } from '@/components/ui/label';
  import DetailsPanel from '../DetailsPanel.svelte';
  import DetailsToggle from '../DetailsToggle.svelte';
  import SavedDialog from './SavedDialog.svelte';
  import { pluginsApi, type PrivateKeyInfo } from '@/lib/contract/plugins';
  import { fmtDateTime } from '@/lib/format';
  import { KEEP_NOBODYS, MAX_KEY_LABEL, isSecretKey, signedBy } from '@/lib/pluginPackages';
  import { PARTY_TITLES, isEmptySlot, isPrivateSlot, sentence } from '@/lib/plugins';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let { summary, rows }: { summary: string; rows?: Snippet } = $props();

  const k = $derived(pluginPackages.keys);
  const keys = $derived(k && k.state === 'ok' && Array.isArray(k.keys) ? k.keys : []);
  const slots = $derived(plugins.rows.filter(isPrivateSlot));
  const free = $derived(slots.some(isEmptySlot));
  const full = $derived(!!k && keys.length >= k.max_keys);

  let makersOpen = $state(false);
  let adding = $state(false);
  let label = $state('');
  let text = $state('');
  let secret = $state(false);
  let labelEl = $state<HTMLInputElement | null>(null);
  let titleEl = $state<HTMLElement | null>(null);
  let addEl = $state<HTMLElement | null>(null);

  function openForm() {
    adding = true;
    pluginPackages.error = null;
    queueMicrotask(() => labelEl?.focus());
  }
  function closeForm() {
    adding = false;
    secret = false;
    label = text = '';
    queueMicrotask(() => (addEl ?? titleEl)?.focus());
  }
  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (!label.trim() || !text.trim()) return;
    secret = isSecretKey(text);
    if (secret) {
      text = '';
      return;
    }
    const name = label.trim();
    if ((await pluginPackages.run('key', () => pluginsApi.addPrivateKey(text, name), 'The key was not added.')) !== 'done') return;
    toast('success', `${name} is on your list`, 'You can install plugins signed with this key now.');
    closeForm();
  }

  let removing = $state.raw<PrivateKeyInfo | null>(null);
  let askRemove = $state(false);
  let askAnew = $state(false);
  const signed = $derived(k && removing ? signedBy(k, removing.key_id) : 0);
  /** With nothing installed the system's own question is enough. */
  function remove(key: PrivateKeyInfo) {
    removing = key;
    if (k && signedBy(k, key.key_id)) askRemove = true;
    else void doRemove(key, 'keep');
  }
  async function doRemove(key: PrivateKeyInfo, saved: 'keep' | 'delete') {
    const ran = await pluginPackages.run('key', () => pluginsApi.removePrivateKey(key.key_id, saved), 'The key was not removed.');
    if (ran === 'done') {
      toast('success', `${key.label} is off your list`);
      queueMicrotask(() => titleEl?.focus());
    }
    return ran;
  }
  async function anew(saved: 'keep' | 'delete') {
    const ran = await pluginPackages.run('anew', () => pluginsApi.startPrivateKeysAnew(saved));
    if (ran === 'done') toast('success', 'The list of makers is new and empty', 'Install your plugins again from their files.');
    return ran;
  }
  /** Asks the password store again, which "Try again" alone does: a look at the list never brings its prompt back. */
  const retry = () => pluginPackages.run('retry', () => pluginsApi.retryPrivateKeys());
  const error = $derived(pluginPackages.errorOf('key'));
</script>

<section id="private-plugins" class="grid scroll-mt-2 gap-2.5" aria-labelledby="private-plugins-t" data-plugin-group="private">
  <h3 id="private-plugins-t" class="flex flex-wrap items-baseline gap-x-2 text-[13px] font-medium">
    <span bind:this={titleEl} tabindex="-1" class="focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2">{PARTY_TITLES.private}</span>
    {#if summary}<span class="text-muted-foreground text-[12px] font-normal">{summary}</span>{/if}
  </h3>
  <p class="text-muted-foreground max-w-[90ch] text-[12.5px]">Plugins you made, or got from somebody else. StarOrg does not see or check them, and cannot stop them: only install one from somebody you trust.</p>
  {#if plugins.list?.packages?.from_file}
    <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
      <Button size="sm" class="pointer-coarse:min-h-11" disabled={pluginPackages.busy.has('file') || (!!k && k.state !== 'ok')} onclick={() => void pluginPackages.fromFile('file')}><FileInput aria-hidden="true" /> {pluginPackages.busy.has('file') ? 'Reading the file…' : 'Install from a file…'}</Button>
      <span class="text-muted-foreground text-[12px]">{free ? 'Pick a .starorg or .zip file. You see what it asks for before anything is installed.' : `${slots.length} of ${slots.length} places are taken: a file can only update what is installed.`}</span>
    </div>
    {#if pluginPackages.errorOf('file')}<p class="text-destructive text-[12.5px]" role="alert">{pluginPackages.errorOf('file')}</p>{/if}
  {/if}
  {@render rows?.()}

  {#if k && k.state !== 'ok'}
    <div class="border-warning/40 bg-warning/10 grid gap-2 rounded-lg border px-3 py-2.5 text-[12.5px]" data-keys-state={k.state}>
      <p role="status">{sentence(k.text)}</p>
      {#if k.state === 'unreadable'}
        <p class="max-w-[90ch]">Something other than StarOrg Codex may have changed it. If that was not you, find out what did before you install a plugin again.</p>
        <p class="max-w-[90ch]">It also happens after the app's data was deleted or put back from a copy. Then start the list anew.</p>
        <div><Button size="sm" variant="destructive" class="pointer-coarse:min-h-11" onclick={() => (askAnew = true)}>Start the list anew…</Button></div>
      {:else}
        {#if k.state === 'no_keyring'}<p class="max-w-[90ch]">Plugins from a file need it, because it guards your list of makers. On Linux that is GNOME Keyring or KWallet, on Windows the Credential Manager.</p>{/if}
        <div><Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={pluginPackages.busy.has('retry')} onclick={() => void retry()}>{pluginPackages.busy.has('retry') ? 'Asking…' : 'Try again'}</Button></div>
        {#if pluginPackages.errorOf('retry')}<p class="text-destructive" role="alert">{pluginPackages.errorOf('retry')}</p>{/if}
      {/if}
    </div>
  {:else if k}
    <DetailsToggle controls="plugin-makers" label={keys.length ? `Makers you trust (${keys.length})` : 'Makers you trust'} class="min-h-8 pointer-coarse:min-h-11" bind:open={makersOpen} />
    <DetailsPanel id="plugin-makers" open={makersOpen} class="text-foreground gap-2.5 text-[12.5px]">
      <p class="text-muted-foreground max-w-[90ch]">Each maker signs their plugins with a key of their own. A maker comes on this list when you install their first plugin.</p>
      {#if keys.length}
        <ul class="m-0 grid list-none gap-1.5 p-0" aria-label="Makers you trust">
          {#each keys as key (key.key_id)}
            {@const n = signedBy(k, key.key_id)}
            <li class="flex flex-wrap items-center gap-x-3 gap-y-1" data-key={key.key_id}>
              <div class="grid min-w-0 flex-1 basis-56 gap-0.5">
                <span class="text-[13px] font-medium break-words">{key.label}</span>
                <span class="text-muted-foreground text-[12px]"><span class="mono">{key.key_id}</span> · added {fmtDateTime(key.added_at)} · {n === 0 ? 'nothing installed' : n === 1 ? '1 plugin installed' : `${n} plugins installed`}</span>
              </div>
              <Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" disabled={pluginPackages.busy.has('key')} aria-label="Remove {key.label}" onclick={() => remove(key)}>Remove…</Button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="text-muted-foreground">Nobody yet.</p>
      {/if}
      {#if adding}
        <form class="grid max-w-xl gap-2.5 border-t pt-2.5" aria-label="Add a maker by hand" onsubmit={add}>
          <div class="grid gap-1">
            <Label for="private-key-label">Your name for them</Label>
            <Input id="private-key-label" bind:ref={labelEl} bind:value={label} maxlength={MAX_KEY_LABEL} autocomplete="off" placeholder="my own plugins" />
          </div>
          <div class="grid gap-1">
            <Label for="private-key-text">Public key</Label>
            <textarea
              id="private-key-text"
              class="mono border-input bg-background focus-visible:border-ring focus-visible:ring-ring/50 min-h-20 w-full rounded-md border px-2.5 py-1.5 text-[12px] break-all outline-none focus-visible:ring-3"
              bind:value={text}
              spellcheck="false"
              autocomplete="off"
              aria-describedby="private-key-hint"
              aria-invalid={secret || undefined}
            ></textarea>
            <p id="private-key-hint" class="text-muted-foreground text-[12px]">The text of the file that ends in <span class="mono">.pub</span>. Only needed when a plugin file does not bring its maker's key. Never paste a private key anywhere.</p>
          </div>
          <p class="max-w-[90ch] text-[12.5px]">Only add your own key, or one of somebody you trust.</p>
          {#if secret}<p class="text-destructive text-[12.5px]" role="alert">That was the private key, and it was not used. Paste the text of the .pub file instead.</p>{/if}
          {#if error}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}
          <div class="flex flex-wrap gap-2">
            <Button type="submit" size="sm" class="pointer-coarse:min-h-11" disabled={pluginPackages.busy.has('key') || !label.trim() || !text.trim()}>{pluginPackages.busy.has('key') ? 'Waiting for your answer…' : 'Add this key'}</Button>
            <Button type="button" size="sm" variant="ghost" class="pointer-coarse:min-h-11" disabled={pluginPackages.busy.has('key')} onclick={closeForm}>Cancel</Button>
          </div>
        </form>
      {:else}
        {#if error && !askRemove}<p class="text-destructive text-[12.5px]" role="alert">{error}</p>{/if}
        <div class="flex flex-wrap items-center gap-2">
          <Button bind:ref={addEl} size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={full} onclick={openForm}>Add a maker by hand…</Button>
          {#if full}<span class="text-muted-foreground text-[12px]">There is room for {k.max_keys} makers. Remove one to add another.</span>{/if}
        </div>
      {/if}
    </DetailsPanel>
  {/if}
</section>

{#if removing}
  {@const key = removing}
  <SavedDialog
    bind:open={askRemove}
    title="Remove {key.label}?"
    description="{signed === 1 ? 'The plugin' : `The ${signed} plugins`} signed with this key {signed === 1 ? 'is' : 'are'} stopped and uninstalled too. Your system asks once more."
    confirmLabel="Remove"
    {error}
    onconfirm={(saved) => doRemove(key, saved)}
  />
{/if}
<SavedDialog
  bind:open={askAnew}
  title="Start the list of makers anew?"
  description="Every maker is removed from the list, and every plugin from a file is uninstalled. You can install them again afterwards. Your system asks once more."
  confirmLabel="Start anew"
  keepHint={k?.nobodys_data ? KEEP_NOBODYS : undefined}
  error={pluginPackages.errorOf('anew')}
  onconfirm={anew}
/>
