//! One player's voice chat, signalled over stdin and stdout, to check the headset's voice against a
//! browser's (`scripts/voice-check.mjs` runs the browser's `voice.ts` in Chrome against it).
//!
//! `cargo run -p quest --example voicecheck -- <our id> <their id>`: it says a 440 Hz tone, prints
//! each signal for the other side as a JSON line `{"peer","kind","json"}`, takes theirs as lines
//! `{"from","kind","json"}`, and once a second prints `status <connections up> <loudest heard>`.
//! It listens on the loopback, which the Mac's firewall leaves alone.

use std::io::BufRead;
use std::sync::Arc;
use std::time::{Duration, Instant};

use quest::voice::{Chat, Heard, Mic, RATE};

fn main() {
    let ids: Vec<u32> = std::env::args().skip(1).map(|arg| arg.parse().expect("an id")).collect();
    let (me, them) = (ids[0], ids[1]);
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().worker_threads(2).build().unwrap();
    let (mic, heard) = (Arc::new(Mic::default()), Arc::new(Heard::default()));
    let mut chat = Chat::new(runtime.handle().clone(), mic.clone(), heard.clone(), Vec::new(), std::net::IpAddr::from([127, 0, 0, 1]));
    chat.receive(them, shared::protocol::RTC_JOIN, "", 0.0);
    chat.set_talking(true);
    let (lines, incoming) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = lines.send(line);
        }
    });
    let started = Instant::now();
    let (mut said, mut loudest, mut told) = (0usize, 0.0f32, 0u64);
    loop {
        let now = started.elapsed().as_secs_f64();
        for line in incoming.try_iter() {
            let Ok(message) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            let from = message["from"].as_u64().unwrap_or(0) as u32;
            let kind = message["kind"].as_u64().unwrap_or(0) as u8;
            chat.receive(from, kind, message["json"].as_str().unwrap_or(""), now);
        }
        chat.update(Some(me), now, |signal| {
            println!("{}", serde_json::json!({ "peer": signal.peer, "kind": signal.kind, "json": signal.json }));
        });
        let due = (now * RATE as f64) as usize;
        let tone: Vec<f32> = (said..due).map(|n| 0.5 * (n as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin()).collect();
        said = due;
        mic.push(&tone);
        let mut out = vec![0.0; 2 * 480];
        heard.add(&mut out, 1.0);
        loudest = out.iter().fold(loudest, |most, sample| most.max(sample.abs()));
        if now as u64 > told {
            told = now as u64;
            println!("status {} {loudest:.3}", chat.status().peers);
            loudest = 0.0;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
