//! The archive identity on a real archive. `#[ignore]`: needs a game install, which is only
//! read (its directory, no file content). One archive per run, so two can be compared:
//!
//! ```text
//! STARORG_P4K=/path/to/LIVE/Data.p4k STARORG_OUT=/tmp/live \
//!   cargo test --release -p starorg-mcp --test identity_real -- --ignored --nocapture
//! diff /tmp/live/inputs.tsv /tmp/hotfix/inputs.tsv
//! ```
//! `STARORG_OUT` gets the memo and `inputs.tsv` (name, size, CRC-32C). Never commit them.

use starorg_gamedata::inputs;
use starorg_mcp::identity;
use std::fmt::Write;
use std::path::PathBuf;
use std::time::Instant;

#[test]
#[ignore = "needs STARORG_P4K (a real Data.p4k) and STARORG_OUT (a scratch folder)"]
fn identity_of_a_real_archive() {
    let var = |n: &str| PathBuf::from(std::env::var_os(n).unwrap_or_else(|| panic!("set {n}")));
    let (p4k, out) = (var("STARORG_P4K"), var("STARORG_OUT"));
    std::fs::create_dir_all(&out).unwrap();

    let t = Instant::now();
    let first = identity::again(Some(&out), &p4k);
    println!("{first:?} walked in {:.2?}", t.elapsed());
    let t = Instant::now();
    assert_eq!(identity::of(Some(&out), &p4k), first);
    println!("remembered in {:.2?}", t.elapsed());
    assert!(first.whole);

    let entries = inputs::entries(&p4k).unwrap();
    let mut list = String::new();
    for e in &entries {
        writeln!(list, "{}\t{}\t{:08x}", e.name, e.uncompressed_size, e.crc32).unwrap();
    }
    std::fs::write(out.join("inputs.tsv"), list).unwrap();
    println!("{} input entries", entries.len());

    let mut all = 0;
    let no_crc = starorg_data::directory::entries(&p4k, |_| true)
        .unwrap()
        .into_iter()
        .inspect(|_| all += 1)
        .filter(|e| e.crc32 == 0)
        .collect::<Vec<_>>();
    let filled = no_crc.iter().filter(|e| e.uncompressed_size > 0).count();
    let input = entries.iter().filter(|e| e.crc32 == 0).count();
    println!(
        "{all} entries; CRC 0: {}, of them with content {filled}, inputs {input}",
        no_crc.len()
    );
}
