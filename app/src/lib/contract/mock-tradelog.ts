/**
 * The Trade log in the in-browser mock. No JSON import here, so node can load it.
 *
 * Off; `&tradelog=on` turns the plugin on with the Rust samples' trades, `empty` without a trade,
 * `nolog` with no Game.log, `nochannel` with no channel either, `reading` in the middle of the older
 * logs, `error` with a file that cannot be read. "Read older game logs" adds the sample's older
 * trades; Clear empties the list for good.
 */
import type { TradeLogLedger, TradeLogRequest, TradeLogStatus, TradeLogView } from './tradelog';

export interface TradeLogSamples {
  trade_log_view?: TradeLogView;
  trade_log_views?: Record<string, TradeLogView>;
  trade_log_read_old?: TradeLogStatus;
}

export function createTradeLogMock(s: TradeLogSamples, param: string | null, fail: (code: 'invalid' | 'not-found' | 'busy', message: string) => never) {
  let on = param !== null && param !== 'off';
  let older = false;
  const noChannel = param === 'nochannel';
  const nothing = noChannel || param === 'nolog' || param === 'error';
  let cleared = nothing || param === 'empty';

  const first: TradeLogStatus | undefined = s.trade_log_view && structuredClone(s.trade_log_view.status);
  if (first) {
    if (noChannel) Object.assign(first, { reader: 'no-channel', channel: null });
    if (param === 'nolog') first.reader = 'no-log';
    if (param === 'reading') first.old_logs = { state: 'reading', channel: first.channel, files: 214, files_read: 87, files_failed: 0 };
    if (param === 'error') first.error = 'cannot read /home/example/.local/share/starorg-codex/telemetry/trades/trades.json: Permission denied; it is not changed until the app starts again';
  }
  let status = first;
  const now = (): TradeLogStatus => (on && status ? structuredClone(status) : fail('invalid', 'Trade log is off.'));

  const ledger = (channel: string | null): TradeLogLedger => {
    const views = s.trade_log_views ?? {};
    const at = channel ?? status?.channel ?? null;
    const v = cleared ? views.empty : at === 'LIVE' ? (older ? views.older : views.LIVE) : views[at ?? ''];
    const l = structuredClone((v ?? views.empty)?.ledger) ?? fail('not-found', 'No sample.');
    return { ...l, channel: at, channels: noChannel ? [] : l.channels };
  };

  return {
    get: () => on,
    set: (v: boolean) => void (on = v),
    handlers: {
      trade_log_view: ({ req }: { req: TradeLogRequest }): TradeLogView => {
        const st = now();
        const l = ledger(req.channel);
        const stamp = `${cleared}/${older}/${l.channel}`;
        return { status: st, stamp, ledger: req.have === stamp ? null : l };
      },
      trade_log_read_old: (): TradeLogStatus => {
        const st = now();
        if (!st.channel) return fail('not-found', 'No game channel was found yet.');
        if (st.old_logs.state === 'reading') return st;
        older = true;
        status = { ...st, old_logs: structuredClone(s.trade_log_read_old?.old_logs ?? st.old_logs) };
        return now();
      },
      trade_log_clear: (): TradeLogStatus => {
        const st = now();
        if (st.error) return fail('busy', `Trade log not cleared: ${st.error}`);
        cleared = true;
        return st;
      },
    },
  };
}
