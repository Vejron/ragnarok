//! Channel voice chat, as the browser's `voice.ts` has it, so the headset and the browser hear each
//! other. Everyone who joined with the same voice channel code hears everyone else on it, wherever
//! they are on the map, at full volume. The server introduces the players on a channel to each
//! other (`RTC_JOIN`) and relays their signalling (`Rtc`); each pair then holds a WebRTC connection
//! of its own (webrtc-rs), so the voice goes peer to peer and never through the server. The voice is
//! Opus (`opus-pure`), one channel at 48 kHz in 20 ms frames, as the browser sends it.
//!
//! [`Chat`] is driven from the game thread and keeps one task on the runtime for each connection.
//! The microphone is pushed into a [`Mic`] from its own audio thread, and what is heard is taken
//! from a [`Heard`] by the mixer on the speakers' thread: neither of those waits on a lock.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use opus_pure::{Application, OpusDecoder, OpusEncoder};
use rtc::media::Sample;
use rtc::media_stream::MediaStreamTrack;
use rtc::rtp_transceiver::rtp_sender::{RTCRtpCodec, RTCRtpCodecParameters, RTCRtpCodingParameters, RTCRtpEncodingParameters, RtpCodecKind};
use shared::protocol::{RTC_ANSWER, RTC_ICE, RTC_JOIN, RTC_OFFER};
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use webrtc::media_stream::track_local::static_sample::TrackLocalStaticSample;
use webrtc::media_stream::track_remote::{TrackRemote, TrackRemoteEvent};
use webrtc::peer_connection::{
    MediaEngine, PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCConfigurationBuilder, RTCIceCandidateInit, RTCIceServer,
    RTCPeerConnectionIceEvent, RTCPeerConnectionState, RTCSessionDescription, Registry, SettingEngineBuilder, register_default_interceptors,
};

/// A connection not up after this long is torn down and tried again, seconds (the browser's `STALL_MS`).
pub const STALL: f64 = 12.0;
/// Samples a second of a voice, in and out: Opus's own rate, and the mixer's.
pub const RATE: usize = 48_000;
const _: () = assert!(RATE == crate::sound::RATE as usize, "voices are added to the mix as they are decoded");
/// Samples in one Opus frame: 20 ms.
pub const FRAME: usize = RATE / 50;
/// What the voice is sent at, bits a second: plenty for speech in Opus.
const BITRATE: i32 = 32_000;
/// The payload type Opus is offered under, the one browsers use.
const OPUS_PAYLOAD: u8 = 111;
/// What is held of a voice before it starts to play, samples (60 ms): enough to ride out the
/// network's jitter.
const START: usize = 3 * FRAME;
/// The most of a voice held, samples (240 ms). Past it the oldest is dropped down to `START`, so a
/// voice that came in a burst, or whose sender's clock runs fast, never falls behind for long.
const MOST: usize = 12 * FRAME;
/// The most of the microphone held unsent, samples (200 ms).
const MIC_MOST: usize = 10 * FRAME;
/// Frames lost in a row that are filled in by the decoder's concealment; a longer gap is left silent.
const CONCEAL: u16 = 5;
/// Signalling candidates kept for a connection whose description has not yet arrived.
const QUEUED: usize = 64;
/// Most of a decoded packet, samples a channel: Opus packets last at most 120 ms.
const PACKET_MOST: usize = 6 * FRAME;
/// The STUN server that finds the way through NATs, the browser's default.
pub const STUN: &str = "stun:stun.l.google.com:19302";

/// A connection's state, as its task last saw it.
const OPENING: u8 = 0;
const CONNECTED: u8 = 1;
const FAILED: u8 = 2;

/// One signalling message for a player, for the server to relay (`C_RTC`).
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    pub peer: u32,
    pub kind: u8,
    pub json: String,
}

/// What a connection's task is told by the game thread.
enum Command {
    Offer(RTCSessionDescription),
    Answer(RTCSessionDescription),
    Ice(RTCIceCandidateInit),
}

/// A connection to one player, from the game thread's side. Dropping it ends its task, which
/// closes the connection.
struct Peer {
    inbox: mpsc::UnboundedSender<Command>,
    /// Which connection to this player it is: signals from an earlier one are not sent.
    serial: u32,
    /// When it was opened, seconds.
    opened: f64,
    state: Arc<AtomicU8>,
    /// Whether the other side's description has been given to it.
    described: bool,
}

/// Where a connection sends the voice, once it is negotiated.
struct Sending {
    serial: u32,
    /// The connection's state: nothing is sent until it is up.
    state: Arc<AtomicU8>,
    track: Arc<TrackLocalStaticSample>,
    ssrc: u32,
    payload: u8,
}

/// What the game thread shares with the tasks.
struct Shared {
    signals: Mutex<std_mpsc::Sender<(u32, Signal)>>,
    heard: Arc<Heard>,
    mic: Arc<Mic>,
    talking: AtomicBool,
    /// Where the voice is sent, by player.
    sending: Mutex<HashMap<u32, Sending>>,
    ice: Vec<String>,
    /// The address the connections listen on.
    address: std::net::IpAddr,
}

impl Shared {
    fn signal(&self, serial: u32, peer: u32, kind: u8, json: String) {
        let _ = self.signals.lock().unwrap().send((serial, Signal { peer, kind, json }));
    }
}

/// How the voice chat stands, for the wrist.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    /// Other players on the channel.
    pub members: usize,
    /// Connections that are up: voices that can be heard.
    pub peers: usize,
    /// The microphone is on.
    pub talking: bool,
}

/// The voice chat on one channel, driven from the game thread.
pub struct Chat {
    runtime: Handle,
    shared: Arc<Shared>,
    signals: std_mpsc::Receiver<(u32, Signal)>,
    /// The players the server said are on our channel (`RTC_JOIN`), until they leave.
    members: BTreeSet<u32>,
    peers: HashMap<u32, Peer>,
    serial: u32,
    /// Our own player, once welcomed.
    me: Option<u32>,
}

impl Chat {
    /// A voice chat whose connections run on `runtime`, sending what `mic` hears and giving what is
    /// heard to `heard`. `ice` are the STUN and TURN servers' URLs, and the connections listen on
    /// `address` ([`local_address`]).
    pub fn new(runtime: Handle, mic: Arc<Mic>, heard: Arc<Heard>, ice: Vec<String>, address: std::net::IpAddr) -> Self {
        let (sender, signals) = std_mpsc::channel();
        let shared = Arc::new(Shared { signals: Mutex::new(sender), heard, mic, talking: AtomicBool::new(false), sending: Mutex::new(HashMap::new()), ice, address });
        runtime.spawn(speak(Arc::downgrade(&shared)));
        Self { runtime, shared, signals, members: BTreeSet::new(), peers: HashMap::new(), serial: 0, me: None }
    }

    pub fn status(&self) -> Status {
        Status {
            members: self.members.len(),
            peers: self.peers.values().filter(|peer| peer.state.load(Ordering::Relaxed) == CONNECTED).count(),
            talking: self.talking(),
        }
    }

    pub fn talking(&self) -> bool {
        self.shared.talking.load(Ordering::Relaxed)
    }

    /// Turns the microphone on or off.
    pub fn set_talking(&mut self, talking: bool) {
        self.shared.talking.store(talking, Ordering::Relaxed);
    }

    /// A fresh session: the server introduces the channel again, so who was on it is forgotten.
    pub fn reset(&mut self) {
        self.peers.clear();
        self.members.clear();
    }

    /// A player left the game.
    pub fn forget(&mut self, id: u32) {
        self.members.remove(&id);
        self.close(id);
    }

    /// Called every frame with our own player: opens a connection to each channel mate who has none,
    /// tears down those that stalled or failed, and hands `send` the signals to relay.
    pub fn update(&mut self, me: Option<u32>, now: f64, mut send: impl FnMut(Signal)) {
        if me != self.me {
            self.peers.clear();
            self.me = me;
        }
        for (serial, signal) in self.signals.try_iter() {
            if self.peers.get(&signal.peer).is_some_and(|peer| peer.serial == serial) {
                send(signal);
            }
        }
        let Some(me) = me else { return };
        // A handshake that never completes (a lost offer, a NAT in the way) is retried from scratch.
        self.peers.retain(|_, peer| match peer.state.load(Ordering::Relaxed) {
            CONNECTED => true,
            FAILED => false,
            _ => now - peer.opened <= STALL,
        });
        // The lower id offers; the higher one waits for it.
        let offering: Vec<u32> = self.members.iter().copied().filter(|&id| id > me && !self.peers.contains_key(&id)).collect();
        for id in offering {
            self.open(id, true, now);
        }
    }

    /// A signalling message from player `from`, relayed by the server.
    pub fn receive(&mut self, from: u32, kind: u8, json: &str, now: f64) {
        // An introduction can come before the welcome tells us who we are, so it is kept regardless.
        if kind == RTC_JOIN {
            self.members.insert(from);
            return;
        }
        let Some(me) = self.me else { return };
        if from == me {
            return;
        }
        match kind {
            RTC_OFFER => {
                // Only the lower id offers, and the server relays only within a channel.
                if from > me || !self.members.contains(&from) {
                    return;
                }
                let Ok(description) = serde_json::from_str::<RTCSessionDescription>(json) else { return };
                // A second offer on a live connection is a fresh start from the other side.
                if self.peers.get(&from).is_some_and(|peer| peer.described) {
                    self.close(from);
                }
                if !self.peers.contains_key(&from) {
                    self.open(from, false, now);
                }
                if let Some(peer) = self.peers.get_mut(&from) {
                    peer.described = true;
                    let _ = peer.inbox.send(Command::Offer(description));
                }
            }
            RTC_ANSWER => {
                let Some(peer) = self.peers.get_mut(&from) else { return };
                let Ok(description) = serde_json::from_str::<RTCSessionDescription>(json) else { return };
                if !peer.described {
                    peer.described = true;
                    let _ = peer.inbox.send(Command::Answer(description));
                }
            }
            RTC_ICE => {
                let Some(peer) = self.peers.get(&from) else { return };
                let Ok(candidate) = serde_json::from_str::<RTCIceCandidateInit>(json) else { return };
                let _ = peer.inbox.send(Command::Ice(candidate));
            }
            _ => {}
        }
    }

    fn open(&mut self, id: u32, offer: bool, now: f64) {
        self.serial += 1;
        let (inbox, commands) = mpsc::unbounded_channel();
        let state = Arc::new(AtomicU8::new(OPENING));
        let peer = Peer { inbox, serial: self.serial, opened: now, state: state.clone(), described: false };
        self.peers.insert(id, peer);
        self.runtime.spawn(converse(id, self.serial, offer, commands, self.shared.clone(), state));
    }

    fn close(&mut self, id: u32) {
        self.peers.remove(&id);
    }
}

/// This machine's address on the network the way out goes through: what the connections listen
/// on. A socket on every address (0.0.0.0) is not matched to the candidates it gives.
pub fn local_address() -> std::net::IpAddr {
    let found = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|socket| {
        // Connecting a UDP socket sends nothing: it only chooses the route.
        socket.connect("8.8.8.8:80")?;
        socket.local_addr()
    });
    found.map_or(std::net::IpAddr::from([127, 0, 0, 1]), |address| address.ip())
}

/// Some 32 random bits, for an RTP stream's id.
fn random() -> u32 {
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(Instant::now().elapsed().as_nanos());
    hasher.finish() as u32
}

/// Opus as the voice is sent and taken: one channel at 48 kHz, written as two in SDP as RFC 7587 has it.
fn opus() -> RTCRtpCodec {
    RTCRtpCodec {
        mime_type: rtc::peer_connection::configuration::media_engine::MIME_TYPE_OPUS.to_owned(),
        clock_rate: RATE as u32,
        channels: 2,
        sdp_fmtp_line: "minptime=10;useinbandfec=1".to_owned(),
        rtcp_feedback: vec![],
    }
}

/// What a connection's events do: candidates are sent once its description has gone, the voice
/// that comes is heard, and its state is kept for the game thread.
struct Events {
    peer: u32,
    serial: u32,
    shared: Arc<Shared>,
    state: Arc<AtomicU8>,
    /// Whether our description has been sent; the candidates found before it, held back.
    described: Mutex<(bool, Vec<RTCIceCandidateInit>)>,
    /// The media section's id in our description, which each candidate names.
    mid: Mutex<Option<String>>,
}

impl Events {
    fn send_candidate(&self, mut candidate: RTCIceCandidateInit) {
        candidate.sdp_mid = self.mid.lock().unwrap().clone();
        if let Ok(json) = serde_json::to_string(&candidate) {
            self.shared.signal(self.serial, self.peer, RTC_ICE, json);
        }
    }

    /// Our description has been sent: the candidates held back follow it.
    fn described(&self, description: &RTCSessionDescription) {
        let mid = description.sdp.lines().find_map(|line| line.strip_prefix("a=mid:")).map(|mid| mid.trim().to_owned());
        *self.mid.lock().unwrap() = mid;
        let held = {
            let mut described = self.described.lock().unwrap();
            described.0 = true;
            std::mem::take(&mut described.1)
        };
        for candidate in held {
            self.send_candidate(candidate);
        }
    }
}

#[async_trait::async_trait]
impl PeerConnectionEventHandler for Events {
    async fn on_ice_candidate(&self, event: RTCPeerConnectionIceEvent) {
        let Ok(candidate) = event.candidate.to_json() else { return };
        {
            let mut described = self.described.lock().unwrap();
            if !described.0 {
                if described.1.len() < QUEUED {
                    described.1.push(candidate);
                }
                return;
            }
        }
        self.send_candidate(candidate);
    }

    async fn on_connection_state_change(&self, state: RTCPeerConnectionState) {
        log::info!("voice: the connection to {} is {state}", self.peer);
        match state {
            RTCPeerConnectionState::Connected => self.state.store(CONNECTED, Ordering::Relaxed),
            RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed => self.state.store(FAILED, Ordering::Relaxed),
            _ => {}
        }
    }

    async fn on_track(&self, track: Arc<dyn TrackRemote>) {
        tokio::spawn(listen(self.peer, track, self.shared.heard.clone()));
    }
}

/// One connection, from its opening to its end: when the game thread drops its inbox, or it fails.
async fn converse(peer: u32, serial: u32, offer: bool, commands: mpsc::UnboundedReceiver<Command>, shared: Arc<Shared>, state: Arc<AtomicU8>) {
    if let Err(error) = negotiate(peer, serial, offer, commands, &shared, &state).await {
        log::warn!("voice: the connection to {peer} failed: {error:#}");
        state.store(FAILED, Ordering::Relaxed);
    }
    let mut sending = shared.sending.lock().unwrap();
    if sending.get(&peer).is_some_and(|sending| sending.serial == serial) {
        sending.remove(&peer);
    }
}

async fn negotiate(peer: u32, serial: u32, offer: bool, mut commands: mpsc::UnboundedReceiver<Command>, shared: &Arc<Shared>, state: &Arc<AtomicU8>) -> Result<()> {
    let mut media = MediaEngine::default();
    media.register_codec(RTCRtpCodecParameters { rtp_codec: opus(), payload_type: OPUS_PAYLOAD }, RtpCodecKind::Audio)?;
    let registry = register_default_interceptors(Registry::new(), &mut media)?;
    let configuration = RTCConfigurationBuilder::new().with_ice_servers(vec![RTCIceServer { urls: shared.ice.clone(), ..Default::default() }]).build();
    let events = Arc::new(Events { peer, serial, shared: shared.clone(), state: state.clone(), described: Mutex::new((false, Vec::new())), mid: Mutex::new(None) });
    let connection = PeerConnectionBuilder::new()
        .with_configuration(configuration)
        .with_media_engine(media)
        .with_interceptor_registry(registry)
        .with_handler(events.clone())
        .with_setting_engine(SettingEngineBuilder::new().with_include_loopback_candidate(shared.address.is_loopback()).build())
        .with_udp_addrs(vec![std::net::SocketAddr::new(shared.address, 0)])
        .build()
        .await?;
    let ssrc = random();
    let track = Arc::new(TrackLocalStaticSample::new(
        Instant::now(),
        MediaStreamTrack::new(
            format!("voice-{ssrc}"),
            format!("voice-{ssrc}"),
            "voice".to_owned(),
            RtpCodecKind::Audio,
            vec![RTCRtpEncodingParameters { rtp_coding_parameters: RTCRtpCodingParameters { ssrc: Some(ssrc), ..Default::default() }, codec: opus(), ..Default::default() }],
        ),
    )?);
    let result = async {
        let mut sender = None;
        if offer {
            sender = Some(connection.add_track(track.clone()).await?);
            let description = connection.create_offer(None).await?;
            connection.set_local_description(description).await?;
            describe(&connection, &events, shared, RTC_OFFER).await?;
        }
        let mut remote = false;
        let mut queued = Vec::new();
        while let Some(command) = commands.recv().await {
            match command {
                Command::Offer(description) if !offer && !remote => {
                    connection.set_remote_description(description).await?;
                    remote = true;
                    // The offered audio section takes our track, which makes it send as well as receive.
                    sender = Some(connection.add_track(track.clone()).await?);
                    for candidate in queued.drain(..) {
                        let _ = connection.add_ice_candidate(candidate).await;
                    }
                    let description = connection.create_answer(None).await?;
                    connection.set_local_description(description).await?;
                    describe(&connection, &events, shared, RTC_ANSWER).await?;
                }
                Command::Answer(description) if offer && !remote => {
                    connection.set_remote_description(description).await?;
                    remote = true;
                    for candidate in queued.drain(..) {
                        let _ = connection.add_ice_candidate(candidate).await;
                    }
                }
                Command::Ice(candidate) if remote => {
                    // A candidate that cannot be used (an end-of-candidates marker) is passed over.
                    let _ = connection.add_ice_candidate(candidate).await;
                }
                Command::Ice(candidate) => {
                    if queued.len() < QUEUED {
                        queued.push(candidate);
                    }
                }
                _ => continue,
            }
            if remote && let Some(sender) = sender.take() {
                let parameters = sender.get_parameters().await?;
                let payload = parameters.rtp_parameters.codecs.first().map(|codec| codec.payload_type).context("the voice has no codec agreed")?;
                shared.sending.lock().unwrap().insert(peer, Sending { serial, state: state.clone(), track: track.clone(), ssrc, payload });
            }
        }
        anyhow::Ok(())
    }
    .await;
    let _ = connection.close().await;
    result
}

/// Sets our description on its way to `peer`, once it is whole.
async fn describe(connection: &impl PeerConnection, events: &Events, shared: &Shared, kind: u8) -> Result<()> {
    let description = connection.local_description().await.context("no description was made")?;
    shared.signal(events.serial, events.peer, kind, serde_json::to_string(&description)?);
    events.described(&description);
    Ok(())
}

/// Decodes a player's voice as it comes and gives it to be heard, filling short gaps in.
async fn listen(peer: u32, track: Arc<dyn TrackRemote>, heard: Arc<Heard>) {
    let Ok(mut decoder) = OpusDecoder::new(RATE as i32, 1) else { return };
    let mut pcm = vec![0.0f32; PACKET_MOST];
    let mut last: Option<u16> = None;
    while let Some(event) = track.poll().await {
        let TrackRemoteEvent::OnRtpPacket(packet) = event else { continue };
        let number = packet.header.sequence_number;
        if let Some(last) = last {
            let gap = number.wrapping_sub(last);
            // One already heard, or come too late to be of use.
            if gap == 0 || gap > u16::MAX / 2 {
                continue;
            }
            if gap <= CONCEAL {
                for _ in 1..gap {
                    if let Ok(count) = decoder.decode(&[], FRAME, &mut pcm) {
                        heard.push(peer, &pcm[..count]);
                    }
                }
            }
        }
        last = Some(number);
        if packet.payload.is_empty() {
            continue;
        }
        if let Ok(count) = decoder.decode(&packet.payload, PACKET_MOST, &mut pcm) {
            heard.push(peer, &pcm[..count]);
        }
    }
    heard.forget(peer);
}

/// Encodes the microphone every 20 ms and sends it down every connection that is up: what it hears
/// while the microphone is on, and silence while it is off, as a browser's disabled track sends.
async fn speak(shared: Weak<Shared>) {
    let Ok(mut encoder) = OpusEncoder::new(RATE as i32, 1, Application::Voip) else { return };
    encoder.bitrate_bps = BITRATE;
    encoder.use_inband_fec = true;
    encoder.packet_loss_perc = 5;
    let mut frame = vec![0.0f32; FRAME];
    let mut packet = vec![0u8; 1500];
    let mut every = tokio::time::interval(Duration::from_millis(20));
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        let Some(shared) = shared.upgrade() else { return };
        let talking = shared.talking.load(Ordering::Relaxed);
        let sending: Vec<(Arc<TrackLocalStaticSample>, u32, u8)> = shared.sending.lock().unwrap().values().filter(|sending| sending.state.load(Ordering::Relaxed) == CONNECTED).map(|sending| (sending.track.clone(), sending.ssrc, sending.payload)).collect();
        // The microphone is drained whether or not anything is sent, so it never stands behind.
        let mut heard = shared.mic.take(&mut frame);
        if sending.is_empty() {
            while shared.mic.take(&mut frame) {}
            continue;
        }
        if !heard || !talking {
            frame.fill(0.0);
            heard = true;
        }
        while heard {
            let Ok(count) = encoder.encode(&frame, FRAME, &mut packet) else { break };
            let sample = Sample { data: bytes::Bytes::copy_from_slice(&packet[..count]), duration: Duration::from_millis(20), ..Sample::new(Instant::now()) };
            for (track, ssrc, payload) in &sending {
                let _ = track.sample_writer(*ssrc, *payload).write_sample(&sample).await;
            }
            heard = talking && shared.mic.take(&mut frame);
        }
    }
}

/// The microphone's samples, pushed from its audio thread and taken a frame at a time to be sent.
#[derive(Default)]
pub struct Mic {
    samples: Mutex<VecDeque<f32>>,
}

impl Mic {
    /// Keeps `samples` (one channel at `RATE`) to be sent. Never waits: when the sender holds the
    /// lock these are dropped, and the oldest go when too much is held.
    pub fn push(&self, samples: &[f32]) {
        let Ok(mut held) = self.samples.try_lock() else { return };
        held.extend(samples.iter().copied());
        let over = held.len().saturating_sub(MIC_MOST);
        held.drain(..over);
    }

    /// Fills `frame` with the oldest frame held, if a whole one is.
    fn take(&self, frame: &mut [f32]) -> bool {
        let mut held = self.samples.lock().unwrap();
        if held.len() < frame.len() {
            return false;
        }
        let length = frame.len();
        for (into, sample) in frame.iter_mut().zip(held.drain(..length)) {
            *into = sample;
        }
        true
    }
}

/// How near the mouth a hand comes to be held up to it, metres, and how far it is taken before it
/// is not: the gap keeps a hand at the edge from switching the microphone on and off.
const MOUTH_NEAR: f32 = 0.16;
const MOUTH_AWAY: f32 = 0.24;
/// Where the mouth is from between the eyes, metres along the head's own right, up and back.
const MOUTH: [f32; 3] = [0.0, -0.09, -0.05];

/// Whether a hand at `hand` is held up to the mouth of a head whose eyes are about `eyes`, turned by
/// `turn` (a unit quaternion x, y, z, w), all about the same origin, as a radio is held to talk into
/// it. `was` is whether it was held there: it stops being only once it is taken away.
pub fn at_mouth(eyes: [f32; 3], turn: [f32; 4], hand: [f32; 3], was: bool) -> bool {
    let off = vkengine::maths::rotate(turn, MOUTH);
    let mouth = [eyes[0] + off[0], eyes[1] + off[1], eyes[2] + off[2]];
    let distance = ((hand[0] - mouth[0]).powi(2) + (hand[1] - mouth[1]).powi(2) + (hand[2] - mouth[2]).powi(2)).sqrt();
    distance < if was { MOUTH_AWAY } else { MOUTH_NEAR }
}

/// How often a microphone that could not be opened is tried again, seconds: the player may be
/// answering the system's question whether the app may record.
const MIC_RETRY: f64 = 2.0;

/// The headset's microphone, feeding a [`Mic`] once the player has let the app record.
pub struct Microphone {
    #[cfg(target_os = "android")]
    stream: Option<ndk::audio::AudioStream>,
    /// Whether the player has been asked to let the app record.
    asked: bool,
    /// When it was last tried, seconds.
    tried: Option<f64>,
    /// Why it cannot be heard, if it cannot.
    pub trouble: Option<&'static str>,
}

impl Microphone {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "android")]
            stream: None,
            asked: false,
            tried: None,
            trouble: Some("no microphone yet"),
        }
    }

    /// Opens the microphone into `mic` if it is not yet open, asking the player's leave the first
    /// time and trying again every [`MIC_RETRY`] seconds until it is given.
    pub fn open(&mut self, mic: &Arc<Mic>, now: f64) {
        if self.trouble.is_none() || self.tried.is_some_and(|tried| now - tried < MIC_RETRY) {
            return;
        }
        self.tried = Some(now);
        self.trouble = self.opened(mic).err();
    }

    #[cfg(target_os = "android")]
    fn opened(&mut self, mic: &Arc<Mic>) -> Result<(), &'static str> {
        use ndk::audio::{AudioCallbackResult, AudioDirection, AudioFormat, AudioInputPreset, AudioStreamBuilder};
        match recording_allowed(!self.asked) {
            Ok(true) => {}
            Ok(false) => {
                self.asked = true;
                return Err("the app may not record");
            }
            Err(error) => {
                log::warn!("voice: could not ask to record: {error:#}");
                return Err("could not ask to record");
            }
        }
        let mic = mic.clone();
        let opened = AudioStreamBuilder::new().and_then(|builder| {
            builder
                .direction(AudioDirection::Input)
                .format(AudioFormat::PCM_Float)
                .channel_count(1)
                .sample_rate(RATE as i32)
                // The headset's own echo cancelling and noise suppression, so the speakers are not sent back.
                .input_preset(AudioInputPreset::VoiceCommunication)
                .data_callback(Box::new(move |_, data, frames| {
                    // One float a frame was asked for.
                    mic.push(unsafe { std::slice::from_raw_parts(data.cast::<f32>(), frames as usize) });
                    AudioCallbackResult::Continue
                }))
                .error_callback(Box::new(|_, error| log::warn!("voice: the microphone stopped: {error:?}")))
                .open_stream()
        });
        match opened.and_then(|stream| stream.request_start().map(|()| stream)) {
            Ok(stream) => {
                log::info!("voice: listening at {} Hz", stream.sample_rate());
                self.stream = Some(stream);
                Ok(())
            }
            Err(error) => {
                log::warn!("voice: no microphone: {error:?}");
                Err("no microphone")
            }
        }
    }

    /// Off the headset there is no microphone: the Mac only checks that the app builds.
    #[cfg(not(target_os = "android"))]
    fn opened(&mut self, _mic: &Arc<Mic>) -> Result<(), &'static str> {
        self.asked = true;
        Err("no microphone")
    }
}

impl Default for Microphone {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether the app may record (`RECORD_AUDIO`), asking the player through the system when `ask` and
/// it may not yet: the answer comes later, so this says no until it has.
#[cfg(target_os = "android")]
fn recording_allowed(ask: bool) -> anyhow::Result<bool> {
    let context = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(context.vm().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { jni::objects::JObject::from_raw(context.context().cast()) };
    let permission = env.new_string("android.permission.RECORD_AUDIO")?;
    // PackageManager.PERMISSION_GRANTED is 0.
    let granted = env.call_method(&activity, "checkSelfPermission", "(Ljava/lang/String;)I", &[(&permission).into()])?.i()? == 0;
    if !granted && ask {
        let asked = env.new_object_array(1, "java/lang/String", &permission)?;
        env.call_method(&activity, "requestPermissions", "([Ljava/lang/String;I)V", &[(&asked).into(), 1.into()])?;
    }
    Ok(granted)
}

/// One player's voice waiting to be heard.
struct Stream {
    peer: u32,
    samples: VecDeque<f32>,
    /// Whether it is playing, or filling up to `START` again after running dry.
    playing: bool,
}

/// The voices that have come, as the connections decode them, for the mixer to add in.
#[derive(Default)]
pub struct Heard {
    streams: Mutex<Vec<Stream>>,
}

impl Heard {
    /// Keeps `samples` of `peer`'s voice (one channel at `RATE`) to be heard.
    pub fn push(&self, peer: u32, samples: &[f32]) {
        let mut streams = self.streams.lock().unwrap();
        let at = match streams.iter().position(|stream| stream.peer == peer) {
            Some(at) => at,
            None => {
                streams.push(Stream { peer, samples: VecDeque::with_capacity(MOST + PACKET_MOST), playing: false });
                streams.len() - 1
            }
        };
        let stream = &mut streams[at];
        stream.samples.extend(samples.iter().copied());
        if stream.samples.len() > MOST {
            let over = stream.samples.len() - START;
            stream.samples.drain(..over);
        }
    }

    /// `peer`'s voice is gone: what was left of it is dropped.
    pub fn forget(&self, peer: u32) {
        self.streams.lock().unwrap().retain(|stream| stream.peer != peer);
    }

    /// Adds the voices to `out`, left and right in turn, at `level`. Never waits or allocates: while
    /// a connection holds the lock, this block is left without them.
    pub fn add(&self, out: &mut [f32], level: f32) {
        let Ok(mut streams) = self.streams.try_lock() else { return };
        for stream in streams.iter_mut() {
            if !stream.playing {
                if stream.samples.len() < START {
                    continue;
                }
                stream.playing = true;
            }
            for frame in out.chunks_exact_mut(2) {
                let Some(sample) = stream.samples.pop_front() else {
                    stream.playing = false;
                    break;
                };
                frame[0] += sample * level;
                frame[1] += sample * level;
            }
        }
    }

    /// Whose voices are playing now.
    pub fn speaking(&self) -> Vec<u32> {
        self.streams.lock().unwrap().iter().filter(|stream| stream.playing).map(|stream| stream.peer).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_waits_for_a_little_to_be_held_then_plays_until_it_runs_dry() {
        let heard = Heard::default();
        let mut out = vec![0.0; 2 * FRAME];
        heard.push(7, &vec![0.5; 2 * FRAME]);
        heard.add(&mut out, 1.0);
        assert!(out.iter().all(|&sample| sample == 0.0), "less than START held is not yet heard");
        heard.push(7, &vec![0.5; 2 * FRAME]);
        heard.add(&mut out, 1.0);
        assert!(out.iter().all(|&sample| sample == 0.5));
        assert_eq!(heard.speaking(), vec![7]);
        // Three frames are left; the fourth block finds it dry.
        for _ in 0..4 {
            heard.add(&mut out, 1.0);
        }
        assert!(heard.speaking().is_empty(), "run dry, it waits to fill again");
    }

    #[test]
    fn a_voice_that_falls_behind_drops_its_oldest() {
        let heard = Heard::default();
        let mut sample = 0.0;
        for _ in 0..20 {
            heard.push(3, &(0..FRAME).map(|_| { sample += 1.0; sample }).collect::<Vec<f32>>());
        }
        let mut out = vec![0.0; 2];
        heard.add(&mut out, 1.0);
        assert!(out[0] > (20 * FRAME - MOST) as f32, "the oldest were dropped: {}", out[0]);
    }

    #[test]
    fn a_hand_held_up_to_the_mouth_talks_until_it_is_taken_away_wherever_the_head_turns() {
        let eyes = [0.3, 1.6, -0.2];
        let ahead = [0.0, 0.0, 0.0, 1.0];
        // Turned to face +x: the mouth is a little along +x of the eyes.
        let half = std::f32::consts::FRAC_PI_4;
        let turned = [0.0, -half.sin(), 0.0, half.cos()];
        let below = |turn: [f32; 4], down: f32, out: f32| {
            let off = vkengine::maths::rotate(turn, [0.0, -down, -out]);
            [eyes[0] + off[0], eyes[1] + off[1], eyes[2] + off[2]]
        };
        assert!(at_mouth(eyes, ahead, below(ahead, 0.1, 0.1), false));
        assert!(at_mouth(eyes, turned, below(turned, 0.1, 0.1), false));
        assert!(!at_mouth(eyes, ahead, below(turned, 0.1, 0.25), false), "held off to the side");
        assert!(!at_mouth(eyes, ahead, below(ahead, 0.5, 0.1), false), "at the chest");
        // At 20 cm it does not start, but it keeps on.
        let edge = below(ahead, 0.09, 0.05 + 0.2);
        assert!(!at_mouth(eyes, ahead, edge, false) && at_mouth(eyes, ahead, edge, true));
    }

    #[test]
    fn the_microphone_is_taken_a_frame_at_a_time_and_never_holds_too_much() {
        let mic = Mic::default();
        let mut frame = vec![0.0; FRAME];
        mic.push(&vec![0.1; FRAME / 2]);
        assert!(!mic.take(&mut frame));
        mic.push(&vec![0.2; 20 * FRAME]);
        assert!(mic.take(&mut frame));
        assert!(frame.iter().all(|&sample| sample == 0.2), "the oldest went past MIC_MOST");
        assert_eq!(mic.samples.lock().unwrap().len(), MIC_MOST - FRAME);
    }

    /// Two chats on one machine, each the other's server: the lower id offers, they connect, and a
    /// tone said into one is heard from the other.
    #[test]
    fn two_players_on_a_channel_connect_and_hear_each_other() {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().worker_threads(2).build().unwrap();
        let made = || {
            let (mic, heard) = (Arc::new(Mic::default()), Arc::new(Heard::default()));
            // On the loopback, which the Mac's firewall leaves alone.
            (Chat::new(runtime.handle().clone(), mic.clone(), heard.clone(), Vec::new(), std::net::IpAddr::from([127, 0, 0, 1])), mic, heard)
        };
        let (mut a, mic_a, _) = made();
        let (mut b, _, heard_b) = made();
        a.receive(2, RTC_JOIN, "", 0.0);
        b.receive(1, RTC_JOIN, "", 0.0);
        a.set_talking(true);
        let started = Instant::now();
        let mut said = 0usize;
        let mut loudest = 0.0f32;
        while started.elapsed() < Duration::from_secs(10) {
            let now = started.elapsed().as_secs_f64();
            let (mut to_b, mut to_a) = (Vec::new(), Vec::new());
            a.update(Some(1), now, |signal| to_b.push(signal));
            b.update(Some(2), now, |signal| to_a.push(signal));
            for signal in to_b {
                assert_eq!(signal.peer, 2);
                b.receive(1, signal.kind, &signal.json, now);
            }
            for signal in to_a {
                assert_eq!(signal.peer, 1);
                a.receive(2, signal.kind, &signal.json, now);
            }
            // A 440 Hz tone, said as fast as it is sent.
            let due = (started.elapsed().as_secs_f64() * RATE as f64) as usize;
            let tone: Vec<f32> = (said..due).map(|n| 0.5 * (n as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin()).collect();
            said = due;
            mic_a.push(&tone);
            let mut out = vec![0.0; 2 * 480];
            heard_b.add(&mut out, 1.0);
            loudest = out.iter().fold(loudest, |most, sample| most.max(sample.abs()));
            if a.status().peers == 1 && b.status().peers == 1 && loudest > 0.2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!((a.status().peers, b.status().peers), (1, 1), "the two connected");
        assert!(loudest > 0.2, "the tone was heard: {loudest}");
    }
}
