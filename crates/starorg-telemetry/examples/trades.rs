//! Prints the commodity trades of Game.log files, to check the parser against real logs:
//! `cargo run -p starorg-telemetry --example trades -- <Game.log>...`
//! Tab separated; nothing is written or sent.

use starorg_telemetry::gamelog::GameLog;

fn main() -> std::io::Result<()> {
    for path in std::env::args_os().skip(1) {
        let mut log = GameLog::new(false);
        log.set_trades(true);
        log.feed_bytes(&std::fs::read(&path)?);
        for t in log.trades().into_iter().flat_map(|t| t.list()) {
            println!(
                "{}\t{:?}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{:?}",
                t.t_ms.unwrap_or_default(),
                t.side,
                t.commodity,
                t.quantity,
                t.unit,
                t.total,
                t.shop,
                t.place.as_deref().unwrap_or("-"),
                t.outcome
            );
        }
    }
    Ok(())
}
