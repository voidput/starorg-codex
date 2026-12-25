<script lang="ts">
  /**
   * The cards above a device's lights (v2-virpil-leds.md "First connect", task V9; devices spec
   * section 12's `no_access` row): the driver's own card (measured, untested, not supported yet)
   * with the plain warning that Virpil lights do nothing yet, "Try this device" for an untested
   * model, "Copy device details" (no serial), and on Linux the rule to save by hand with Copy
   * buttons. The app never installs the rule and never runs the commands.
   */
  import * as Card from '@/components/ui/card';
  import { Button } from '@/components/ui/button';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { DeviceDetail } from '@/lib/contract/devices';
  import { devicesApi } from '@/lib/contract/devices';
  import { toContractError } from '@/lib/contract/client';
  import { deviceDetails, ruleFileText, supportCard } from '@/lib/devices';
  import { toast } from '@/lib/stores/toast.svelte';

  let { detail, onchanged }: { detail: DeviceDetail; onchanged: () => void } = $props();

  const support = $derived(detail.device.support);
  const card = $derived(support ? supportCard(support, detail.device.state) : null);
  const rule = $derived(detail.linux_rule);
  /** "Try this device": the first light was lit; waiting for the answer. */
  let asking = $state(false);
  let busy = $state(false);

  async function copy(text: string, what: string) {
    try {
      await navigator.clipboard.writeText(text);
      toast('success', `${what} copied`);
    } catch {
      toast('error', 'The clipboard is not available here');
    }
  }

  async function tryDevice() {
    const first = detail.outputs[0];
    if (!first) return;
    busy = true;
    try {
      await devicesApi.test(detail.device.id, first.id);
      asking = true;
    } catch (e) {
      toast('error', 'Could not light the device', toContractError(e).message);
    } finally {
      busy = false;
    }
  }

  async function answer(works: boolean) {
    busy = true;
    try {
      await devicesApi.tryDevice(detail.device.id, works);
      asking = false;
      onchanged();
    } catch (e) {
      toast('error', 'Could not save the answer', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
</script>

{#if support && card}
  <Card.Root>
    <Card.Header>
      <Card.Title class="flex flex-wrap items-center gap-2 text-[15px]">
        Virpil LEDs
        <ToneBadge tone={card.tone} label={card.title} />
      </Card.Title>
    </Card.Header>
    <Card.Content class="grid gap-2 text-[13px]">
      {#each card.lines as l (l)}<p>{l}</p>{/each}
      {#if asking}
        <div class="flex flex-wrap items-center gap-2" role="group" aria-label="Did a light change?">
          <span>Did a light change?</span>
          <Button size="sm" class="min-h-11" disabled={busy} onclick={() => void answer(true)}>Yes</Button>
          <Button size="sm" variant="outline" class="min-h-11" disabled={busy} onclick={() => void answer(false)}>No</Button>
        </div>
      {/if}
      <div class="flex flex-wrap gap-2">
        {#if card.canTry && !asking}
          <Button size="sm" variant="outline" class="min-h-11" disabled={busy || !detail.outputs.length} onclick={() => void tryDevice()}>Try this device</Button>
        {/if}
        {#if card.canCopy}
          <Button size="sm" variant="outline" class="min-h-11" onclick={() => void copy(deviceDetails(detail.device), 'Device details')}>Copy device details</Button>
        {/if}
      </div>
    </Card.Content>
  </Card.Root>
{/if}

{#if rule}
  <Card.Root>
    <Card.Header>
      <Card.Title class="text-[15px]">Let the app open the device (Linux)</Card.Title>
      <Card.Description>Save this rule under the file name shown, as root. The app shows it and never installs it.</Card.Description>
    </Card.Header>
    <Card.Content class="grid gap-3 text-[13px]">
      <div class="grid gap-1">
        <span class="mono text-[12px]">{rule.file}</span>
        <pre class="bg-muted overflow-x-auto rounded-md p-2 text-[12px]">{rule.rule}</pre>
        <Button size="sm" variant="outline" class="min-h-11 justify-self-start" onclick={() => void copy(ruleFileText(rule), 'The rule')}>Copy the rule</Button>
      </div>
      <div class="grid gap-1">
        <span>Then run:</span>
        <pre class="bg-muted overflow-x-auto rounded-md p-2 text-[12px]">{rule.commands.join('\n')}</pre>
        <Button size="sm" variant="outline" class="min-h-11 justify-self-start" onclick={() => void copy(rule.commands.join('\n') + '\n', 'The commands')}>Copy the commands</Button>
      </div>
      <p class="text-muted-foreground text-[12px]">{rule.note} Unplug the device and plug it in again afterwards.</p>
    </Card.Content>
  </Card.Root>
{/if}
