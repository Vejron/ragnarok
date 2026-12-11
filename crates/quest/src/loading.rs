//! What the headset shows while the server's files are fetched (QUEST.md's "Fetching the world"):
//! a panel ahead of the eyes saying from where, how far it has got and, if it could not, why. The
//! fetch runs on a thread of its own ([`Fetch`]), and the frame loop draws the panel over the bare
//! sky until it is done.

use client_core::Server;
use client_core::files::{Progress, Synced};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use vkengine::hud::{Align, Sheet, rgb, width_of};

/// How far ahead of the eyes the panel hangs, metres.
const AHEAD: f32 = 1.4;
/// How far under the eyes its middle is, metres.
const UNDER: f32 = 0.1;
/// How far the head may turn from the panel, or step from where it was hung, before it is hung
/// again in front of them: radians and metres.
const TURNED: f32 = 0.9;
const STEPPED: f32 = 1.5;
/// How wide and tall the panel is, metres.
const WIDTH: f32 = 0.8;
const HEIGHT: f32 = 0.32;
/// How tall its title's letters are and the rest's, metres.
const TITLE: f32 = 0.04;
const LETTER: f32 = 0.024;
/// How many lines a reason for failing may take before the rest is cut.
const REASON_LINES: usize = 3;
/// The margin inside the plate, metres.
const MARGIN: f32 = 0.05;
/// The panel's colours, as 0xRRGGBB.
const PLATE: u32 = 0x10_14_18;
const INK: u32 = 0xE8_F0_F4;
const DIM: u32 = 0x9A_A6_AE;
const FILLED: u32 = 0x7C_C4_E8;
const FAILED: u32 = 0xF0_7A_6A;

/// The fetch of a server's files into the app's mirror of them, on a thread of its own.
pub struct Fetch {
    /// The server, as the player is told of it.
    pub from: String,
    progress: Arc<Mutex<Progress>>,
    job: Option<JoinHandle<anyhow::Result<Synced>>>,
    /// How it ended, once it has: what it did, or why it could not.
    pub ended: Option<Result<Synced, String>>,
}

impl Fetch {
    /// Starts fetching what `server` hands out into the mirror `into` (`client_core::files::sync`).
    pub fn start(server: &Server, into: PathBuf) -> Self {
        let base = server.files_base();
        log::info!("fetching the world's files from {base} into {}", into.display());
        let progress = Arc::new(Mutex::new(Progress::default()));
        let told = progress.clone();
        let job = std::thread::spawn(move || {
            let mut part = 0;
            client_core::files::sync(&base, &into, |now| {
                *told.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = *now;
                // A line in the log a twentieth of the way, and at the end.
                let reached = now.done * 20 / now.files.max(1);
                if reached > part || now.done == now.files {
                    part = reached;
                    log::info!("files: {} of {}, {} fetched, {:.1} MB", now.done, now.files, now.fetched, now.bytes as f64 / 1e6);
                }
            })
        });
        Self { from: named(server), progress, job: Some(job), ended: None }
    }

    /// How far it has got.
    pub fn progress(&self) -> Progress {
        *self.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// How it ended, once it has; `None` while it goes on.
    pub fn poll(&mut self) -> Option<&Result<Synced, String>> {
        if self.job.as_ref().is_some_and(JoinHandle::is_finished) {
            let ended = match self.job.take().map(JoinHandle::join) {
                Some(Ok(Ok(synced))) => {
                    if synced.offline {
                        log::warn!("the server's files could not be fetched: playing the {} fetched before", synced.files);
                    } else {
                        log::info!("{} files, {} fetched ({:.1} MB), {} removed", synced.files, synced.fetched, synced.bytes as f64 / 1e6, synced.removed);
                    }
                    Ok(synced)
                }
                Some(Ok(Err(error))) => Err(format!("{error:#}")),
                _ => Err("fetching the files panicked".to_owned()),
            };
            if let Err(why) = &ended {
                log::error!("the world could not be fetched: {why}");
            }
            self.ended = Some(ended);
        }
        self.ended.as_ref()
    }
}

/// A server as the player is told of it: its host, and a development server's port.
pub fn named(server: &Server) -> String {
    match server {
        Server::Production(host) => host.clone(),
        Server::Development(host, port) => format!("{host}:{port}"),
    }
}

/// Writes the panel into `sheet`: fetching from `from`, `progress` of the way, or failed for `why`.
/// Its middle is the sheet's origin, its face its +z.
pub fn write(sheet: &mut Sheet, from: &str, progress: Progress, why: Option<&str>) {
    sheet.clear();
    sheet.plate([0.0, 0.0], [WIDTH, HEIGHT], 0.03, 0.0, rgb(PLATE, 0.85));
    let left = -WIDTH * 0.5 + MARGIN;
    let top = HEIGHT * 0.5 - MARGIN;
    match why {
        Some(why) => {
            sheet.text([left, top - TITLE], TITLE, rgb(FAILED, 1.0), "Could not fetch the world", Align::Left);
            sheet.text([left, top - TITLE - 0.06], LETTER, rgb(INK, 1.0), &format!("from {from}"), Align::Left);
            for (i, line) in wrapped(why, LETTER, WIDTH - 2.0 * MARGIN, REASON_LINES).iter().enumerate() {
                sheet.text([left, top - TITLE - 0.11 - i as f32 * LETTER * 1.6], LETTER, rgb(DIM, 1.0), line, Align::Left);
            }
        }
        None => {
            let title = if progress.files == 0 { "Asking for the world" } else if progress.fetched == 0 { "Checking the world" } else { "Fetching the world" };
            sheet.text([left, top - TITLE], TITLE, rgb(INK, 1.0), title, Align::Left);
            sheet.text([left, top - TITLE - 0.06], LETTER, rgb(DIM, 1.0), &format!("from {from}"), Align::Left);
            let share = if progress.files == 0 { 0.0 } else { progress.done as f32 / progress.files as f32 };
            sheet.bar([left, -0.035], WIDTH - 0.1, 0.022, share, rgb(FILLED, 1.0), rgb(INK, 0.15));
            if progress.files > 0 {
                let said = format!("{} of {} files, {} fetched, {:.1} MB", progress.done, progress.files, progress.fetched, progress.bytes as f64 / 1e6);
                sheet.text([left, -0.1], LETTER, rgb(DIM, 1.0), &said, Align::Left);
            }
        }
    }
}

/// `text` broken between its words into lines no wider than `width` at letters `height` tall, at
/// most `most` of them, the last cut short with "..." if there is more. A word wider than a line is
/// cut too.
pub fn wrapped(text: &str, height: f32, width: f32, most: usize) -> Vec<String> {
    let fits = |line: &str| width_of(line, height) <= width;
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if fits(&format!("{line} {word}")) => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    let more = lines.len() > most;
    lines.truncate(most);
    for (i, line) in lines.iter_mut().enumerate() {
        let last = i + 1 == most;
        if (last && more) || !fits(line) {
            while !line.is_empty() && !fits(&format!("{line}...")) {
                line.pop();
            }
            line.push_str("...");
        }
    }
    lines
}

/// Where a panel that stays put hangs: ahead of the eyes where they were looking when it was hung,
/// and again in front of them once the head has turned or stepped well away from it.
#[derive(Default)]
pub struct Board {
    /// Where its middle is, metres, and the way from the eyes to it on the ground, radians from -z
    /// towards +x.
    hung: Option<([f32; 3], f32)>,
}

impl Board {
    /// Where the panel's middle is and how it is turned (a unit quaternion x, y, z, w), for eyes at
    /// `eye` that look along `ahead`, about the same origin.
    pub fn hung(&mut self, eye: [f32; 3], ahead: [f32; 3]) -> ([f32; 3], [f32; 4]) {
        let heading = ahead[0].atan2(-ahead[2]);
        let away = |(middle, at): ([f32; 3], f32)| {
            let turned = (heading - at + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            let stepped = (eye[0] - middle[0] + at.sin() * AHEAD).hypot(eye[2] - middle[2] - at.cos() * AHEAD);
            turned.abs() > TURNED || stepped > STEPPED
        };
        let (middle, at) = match self.hung.filter(|&hung| !away(hung)) {
            Some(hung) => hung,
            None => {
                let hung = ([eye[0] + heading.sin() * AHEAD, eye[1] - UNDER, eye[2] - heading.cos() * AHEAD], heading);
                self.hung = Some(hung);
                hung
            }
        };
        // Turned about the vertical so that its face, its own +z, looks back along the way to it.
        let half = -at * 0.5;
        (middle, [0.0, half.sin(), 0.0, half.cos()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vkengine::maths::rotate;

    #[test]
    fn the_board_hangs_ahead_and_faces_the_eyes_and_stays_put_until_the_head_turns_well_away() {
        let mut board = Board::default();
        let eye = [1.0, 1.6, 2.0];
        for ahead in [[0.0, 0.0, -1.0], [1.0, -0.3, 0.0], [-0.5, 0.2, 0.8]] {
            let mut board = Board::default();
            let (middle, orientation) = board.hung(eye, ahead);
            let to_eye = [eye[0] - middle[0], eye[2] - middle[2]];
            assert!((to_eye[0].hypot(to_eye[1]) - AHEAD).abs() < 1e-4);
            assert!((eye[1] - middle[1] - UNDER).abs() < 1e-6);
            let face = rotate(orientation, [0.0, 0.0, 1.0]);
            assert!((face[0] * to_eye[0] + face[2] * to_eye[1]) / AHEAD > 0.999, "{face:?} {to_eye:?}");
        }
        let (first, _) = board.hung(eye, [0.0, 0.0, -1.0]);
        // A glance to the side leaves it where it was; a turn right round hangs it again ahead.
        assert_eq!(board.hung(eye, [0.5, 0.0, -1.0]).0, first);
        let (again, _) = board.hung(eye, [1.0, 0.0, 1.0]);
        assert!(again[2] > eye[2] && again[0] > eye[0], "{again:?}");
    }

    #[test]
    fn the_panel_says_how_far_the_fetch_has_got_or_why_it_failed() {
        let mut sheet = Sheet::default();
        write(&mut sheet, "game.example.com", Progress { done: 312, files: 1840, fetched: 120, bytes: 41_000_000 }, None);
        assert!(sheet.said().contains("Fetching the world"));
        assert!(sheet.said().contains("312 of 1840 files, 120 fetched, 41.0 MB"));
        write(&mut sheet, "10.0.0.2:8798", Progress::default(), Some("fetching http://10.0.0.2:8799/files.json, with nothing fetched before: connection refused, and a great deal more said about it than fits"));
        assert!(sheet.said().contains("Could not fetch the world"));
        // Every line stays inside the plate, the reason broken over lines and cut short.
        let lines: Vec<&str> = sheet.said().lines().collect();
        assert!(lines.iter().enumerate().all(|(i, line)| width_of(line, if i == 0 { TITLE } else { LETTER }) <= WIDTH - 2.0 * MARGIN), "{lines:?}");
        assert!(lines.len() <= 2 + REASON_LINES, "{lines:?}");
        assert!(lines.last().is_some_and(|line| line.ends_with("...")), "{lines:?}");
    }
}
