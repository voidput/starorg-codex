<script lang="ts">
  /**
   * Pick a button's action (docs/plans/specs/v2-panel-designer.md 3.1): the game's own list while
   * it answers, else the actions this app knows; only names that pass the gate's rule. A
   * dangerous action is marked and takes a second, confirming click (ConfirmButton, the app's
   * two-click pattern); on screen it still asks every time it is pressed, with its real name (`armed`: it is held for 1 second first).
   * A name typed by hand is checked by the same rule.
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Input } from '@/components/ui/input';
  import { Button } from '@/components/ui/button';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import '@/lib/designer/wheelMenu';
  import { actionChoices } from '@/lib/designer/catalog';
  import { DANGEROUS_ACTIONS, validActionName } from '@/lib/designer/panel';
  import { BUILTIN_PANELS } from '@/lib/designer/builtins/index';
  import { buttonsOf } from '@/lib/designer/panel';
  import { ACTION_WORDS, humanName } from '@/lib/telemetry';
  import { telemetryApi, type TelemetryActions } from '@/lib/contract/telemetry';
  import { cn } from '@/lib/utils';

  let { open = $bindable(false), current = '', armed = false, onpick }: { open: boolean; current?: string; /** For an indicator's press: a dangerous action is armed by holding there, a key asks. */ armed?: boolean; onpick: (action: string) => void } = $props();

  const uid = $props.id();
  let query = $state('');
  let typed = $state('');
  let game = $state.raw<TelemetryActions | null>(null);

  // The game's list, read when the picker opens (empty while no stream runs).
  $effect(() => {
    if (!open) return;
    let live = true;
    telemetryApi
      .actions()
      .then((a) => live && (game = a))
      .catch(() => live && (game = null));
    return () => {
      live = false;
    };
  });

  const known = [...Object.keys(ACTION_WORDS), ...Object.values(BUILTIN_PANELS).flatMap((p) => buttonsOf(p).map((b) => b.action)), ...DANGEROUS_ACTIONS];
  const dangerous = $derived(game?.dangerous?.length ? game.dangerous : DANGEROUS_ACTIONS);
  const fromGame = $derived(!!game && Array.isArray(game.actions) && game.actions.length > 0);
  const groups = $derived(actionChoices(fromGame ? game!.actions : null, { dangerous, known, query }));
  const typedOk = $derived(validActionName(typed.trim()));

  function pick(a: string) {
    onpick(a);
    open = false;
  }
</script>

<Dialog.Root bind:open onOpenChange={(o) => !o && ((query = ''), (typed = ''))}>
  <Dialog.Content class="sm:max-w-xl">
    <Dialog.Header>
      <Dialog.Title>Pick an action</Dialog.Title>
      <Dialog.Description>
        {fromGame ? "The game's own list of actions." : 'The game is not answering now: these are the actions this app knows. Type another by its id below.'} Dangerous actions are marked and {armed ? 'have to be held 1 second before they press' : 'always ask before they press'}.
      </Dialog.Description>
    </Dialog.Header>
    <label for="{uid}-q" class="sr-only">Search actions</label>
    <Input id="{uid}-q" type="search" placeholder="Search: lights, gear, shields…" bind:value={query} autocomplete="off" />
    <div class="-mx-1 max-h-[45dvh] overflow-y-auto px-1">
      {#each groups as g (g.label)}
        <section class="mb-3" aria-label={g.label}>
          <h3 class="text-muted-foreground mb-1 text-[11px] font-semibold tracking-wide uppercase">{g.label}</h3>
          <ul class="grid gap-1">
            {#each g.actions as a (a.action)}
              <li class={cn('flex items-center gap-2 rounded-md border px-2.5 py-1.5', current === a.action && 'border-primary bg-primary/10', a.dangerous && 'border-destructive/40')}>
                <span class="min-w-0 flex-1">
                  <span class="block text-[13px] font-medium">{a.words}</span>
                  <span class="mono text-muted-foreground block text-[11px]">{a.action}</span>
                </span>
                {#if a.dangerous}
                  <span class="text-destructive flex items-center gap-1 text-[11.5px] font-semibold"><TriangleAlert class="size-3.5" aria-hidden="true" /> Dangerous</span>
                  <ConfirmButton size="sm" confirmLabel={armed ? 'Use it: held to arm' : 'Use it: it asks every time'} aria-label="Use {a.words} (dangerous: {armed ? 'held 1 second to arm' : 'asks every time'})" onconfirm={() => pick(a.action)}>Use</ConfirmButton>
                {:else}
                  <Button size="sm" variant="outline" aria-label="Use {a.words}" onclick={() => pick(a.action)}>Use</Button>
                {/if}
              </li>
            {/each}
          </ul>
        </section>
      {:else}
        <p class="text-muted-foreground py-4 text-center text-[13px]">No action matches.</p>
      {/each}
    </div>
    <form
      class="flex flex-wrap items-end gap-2 border-t pt-3"
      onsubmit={(e) => {
        e.preventDefault();
        if (typedOk && !dangerous.includes(typed.trim())) pick(typed.trim());
      }}
    >
      <div class="grid min-w-0 flex-1 gap-1">
        <label for="{uid}-id" class="text-[12px] font-medium">Action id</label>
        <Input id="{uid}-id" class="mono" placeholder="v_lights" bind:value={typed} aria-invalid={typed.trim() !== '' && !typedOk} aria-describedby="{uid}-idhint" autocomplete="off" />
      </div>
      <Button type="submit" variant="outline" disabled={!typedOk || dangerous.includes(typed.trim())}>Use this id</Button>
      <p id="{uid}-idhint" class="text-muted-foreground w-full text-[11.5px]">
        {#if typed.trim() !== '' && !typedOk}Lower-case letters, digits and _ only, up to 64.{:else if dangerous.includes(typed.trim())}{humanName(typed.trim())} is dangerous: pick it from the list above.{:else}For an action the list does not show yet.{/if}
      </p>
    </form>
  </Dialog.Content>
</Dialog.Root>
