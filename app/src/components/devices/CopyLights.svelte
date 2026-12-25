<script lang="ts">
  /**
   * "Copy lights from another channel" (devices spec Open 1, task D16): lights live in each
   * channel's profile, so a channel starts with none; this copies another channel's whole set
   * here, replacing what this channel has. Asks before it replaces.
   */
  import * as Card from '@/components/ui/card';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import { devicesApi } from '@/lib/contract/devices';
  import type { ChannelRef } from '@/lib/contract/types';
  import { toContractError } from '@/lib/contract/client';
  import { COPY_NOTE, copyChoices } from '@/lib/devices';
  import { toast } from '@/lib/stores/toast.svelte';

  let { channel, channels, readOnly, onchanged }: { channel: ChannelRef; channels: { channel: string }[]; readOnly: boolean; onchanged: () => void } = $props();

  const choices = $derived(copyChoices(channels, channel.channel));
  let from = $state<string | null>(null);
  let busy = $state(false);

  async function copy() {
    if (!from) return;
    busy = true;
    try {
      await devicesApi.copy({ install: channel.install, channel: from }, channel);
      toast('success', `Copied the lights of ${from} to ${channel.channel}`);
      onchanged();
    } catch (e) {
      toast('error', 'Could not copy the lights', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
</script>

{#if choices.length && !readOnly}
  <Card.Root>
    <Card.Header>
      <Card.Title class="text-[15px]">Copy lights from another channel</Card.Title>
      <Card.Description>{COPY_NOTE}</Card.Description>
    </Card.Header>
    <Card.Content class="flex flex-wrap items-center gap-2">
      <SelectField options={choices} value={from} onchange={(v) => (from = v)} ariaLabel="Copy the lights of" placeholder="Pick a channel" class="min-h-11" />
      <ConfirmButton size="sm" variant="outline" class="min-h-11" disabled={!from || busy} confirmLabel="Replace {channel.channel}'s lights?" onconfirm={() => void copy()}>Copy to {channel.channel}</ConfirmButton>
    </Card.Content>
  </Card.Root>
{/if}
