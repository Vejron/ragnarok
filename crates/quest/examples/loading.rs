//! The panel the headset shows while it fetches a server's files (`quest::loading`), written out as
//! lines for `vkengine`'s `shot` example to draw on the Mac:
//!
//! ```sh
//! cargo run -p quest --example loading -- fetching /tmp/loading.lines
//! cargo run --release -p vkengine --example shot -- --at 300,-528 --panel /tmp/loading.lines --out loading.png
//! ```
//!
//! The first argument is how the fetch stands: `asking` (the server's list not yet in), `checking`
//! (the mirror being hashed), `fetching` (files coming) or `failed`. `shot` hangs a panel 0.4 m from
//! the eyes, where the headset hangs this one 1.4 m off, so the lines are shrunk to look as big.

use anyhow::{Result, bail};
use client_core::files::Progress;
use vkengine::hud::{Sheet, write_lines};

/// How much nearer `shot` hangs a panel than the headset hangs this one.
const NEARER: f32 = 0.4 / 1.4;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [state, out] = args.as_slice() else { bail!("usage: loading <asking|checking|fetching|failed> <out.lines>") };
    let (progress, why) = match state.as_str() {
        "asking" => (Progress::default(), None),
        "checking" => (Progress { done: 612, files: 1840, fetched: 0, bytes: 0 }, None),
        "fetching" => (Progress { done: 1312, files: 1840, fetched: 420, bytes: 41_000_000 }, None),
        "failed" => (Progress::default(), Some("fetching http://192.168.1.20:8799/files.json, with nothing fetched before: error sending request: connection refused")),
        other => bail!("no such state {other}"),
    };
    let mut sheet = Sheet::default();
    quest::loading::write(&mut sheet, "192.168.1.20:8798", progress, why);
    let lines: Vec<_> = sheet
        .lines
        .iter()
        .map(|line| vkengine::hud::Line { from: line.from.map(|c| c * NEARER), to: line.to.map(|c| c * NEARER), radius: line.radius * NEARER, breadth: line.breadth * NEARER, ..*line })
        .collect();
    std::fs::write(out, write_lines(&lines))?;
    print!("{}", sheet.said());
    Ok(())
}
