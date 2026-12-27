//! Every message the server sends, decoded by its tag into the structs of `shared::protocol`, and the
//! messages a client sends. The browser's codec is generated from the same structs
//! (`client/src/net/messages.generated.ts`); here they are the structs themselves.

use shared::consts::PROTOCOL_VERSION;
use shared::protocol::*;

/// One message from the server.
#[derive(Clone, Debug, PartialEq)]
pub enum ServerMessage {
    Welcome(Welcome),
    Snapshot(Snapshot),
    Pong(Pong),
    Leave(Leave),
    Kill(Kill),
    Scores(Scores),
    Destroyed(Destroyed),
    Damaged(Damaged),
    Hit(Hit),
    Rtc(Rtc),
    Carved(Carved),
    Profiles(Profiles),
    Notice(Notice),
    Built(Built),
    Cratered(Cratered),
    Dug(Dug),
    Armor(Armor),
    Marks(Marks),
    Backpack(Backpack),
    Gates(Gates),
    Jobs(Jobs),
    Delivered(Delivered),
    Healed(Healed),
    Regrown(Regrown),
    Washed(Washed),
    Ordered(Ordered),
    Sold(Sold),
    Front(Front),
    Promoted(Promoted),
    Earned(Earned),
    Toll(Toll),
}

/// Whether `decode_server` knows the server message tagged `tag`.
pub fn handles(tag: u8) -> bool {
    matches!(
        tag,
        S_WELCOME | S_SNAPSHOT | S_PONG | S_LEAVE | S_KILL | S_SCORES | S_DESTROYED | S_DAMAGED | S_HIT | S_RTC | S_CARVED | S_PROFILES | S_NOTICE | S_BUILT | S_CRATERED | S_DUG | S_ARMOR | S_MARKS | S_BACKPACK | S_GATES | S_JOBS | S_DELIVERED | S_HEALED | S_REGROWN | S_WASHED | S_ORDERED | S_SOLD | S_FRONT | S_PROMOTED | S_EARNED | S_TOLL
    )
}

/// Decodes any server message, or `None` for anything malformed or unknown.
pub fn decode_server(bytes: &[u8]) -> Option<ServerMessage> {
    use ServerMessage as M;
    Some(match peek_tag(bytes)? {
        S_WELCOME => M::Welcome(decode(bytes)?),
        S_SNAPSHOT => M::Snapshot(decode(bytes)?),
        S_PONG => M::Pong(decode(bytes)?),
        S_LEAVE => M::Leave(decode(bytes)?),
        S_KILL => M::Kill(decode(bytes)?),
        S_SCORES => M::Scores(decode(bytes)?),
        S_DESTROYED => M::Destroyed(decode(bytes)?),
        S_DAMAGED => M::Damaged(decode(bytes)?),
        S_HIT => M::Hit(decode(bytes)?),
        S_RTC => M::Rtc(decode(bytes)?),
        S_CARVED => M::Carved(decode(bytes)?),
        S_PROFILES => M::Profiles(decode(bytes)?),
        S_NOTICE => M::Notice(decode(bytes)?),
        S_BUILT => M::Built(decode(bytes)?),
        S_CRATERED => M::Cratered(decode(bytes)?),
        S_DUG => M::Dug(decode(bytes)?),
        S_ARMOR => M::Armor(decode(bytes)?),
        S_MARKS => M::Marks(decode(bytes)?),
        S_BACKPACK => M::Backpack(decode(bytes)?),
        S_GATES => M::Gates(decode(bytes)?),
        S_JOBS => M::Jobs(decode(bytes)?),
        S_DELIVERED => M::Delivered(decode(bytes)?),
        S_HEALED => M::Healed(decode(bytes)?),
        S_REGROWN => M::Regrown(decode(bytes)?),
        S_WASHED => M::Washed(decode(bytes)?),
        S_ORDERED => M::Ordered(decode(bytes)?),
        S_SOLD => M::Sold(decode(bytes)?),
        S_FRONT => M::Front(decode(bytes)?),
        S_PROMOTED => M::Promoted(decode(bytes)?),
        S_EARNED => M::Earned(decode(bytes)?),
        S_TOLL => M::Toll(decode(bytes)?),
        _ => return None,
    })
}

/// The newest input frames, oldest first, on top of the newest snapshot rebuilt (`baseline`, 0 for none).
pub fn encode_input(frames: &[InputFrame], baseline: u32) -> Vec<u8> {
    encode(&ClientInput { tag: C_INPUT, version: PROTOCOL_VERSION, baseline, frames: frames.to_vec() })
}

pub fn encode_ping(nonce: u32) -> Vec<u8> {
    encode(&Ping { tag: C_PING, nonce })
}

/// The client is closing its session, for `reason` (`BYE_*`), having found `why` (`WHY_*`) wrong.
pub fn encode_bye(reason: u8, why: u8) -> Vec<u8> {
    encode(&Bye { tag: C_BYE, reason, why })
}

/// Where a Titan's pilot wants its fists, centimetres in its hull frame.
pub fn encode_hands(hands: ClientHands) -> Vec<u8> {
    encode(&ClientHands { tag: C_HANDS, ..hands })
}

/// Where a gun held in the player's own hands is: its muzzle from the middle of their capsule,
/// centimetres, and the way its barrel points, milliradians.
pub fn encode_aim(aim: ClientAim) -> Vec<u8> {
    encode(&ClientAim { tag: C_AIM, ..aim })
}

/// A tap on the delivery phone (`PHONE_*`). Goes down the signaling stream, not as a datagram.
pub fn encode_phone(action: u8, job: u32) -> Vec<u8> {
    encode(&Phone { tag: C_PHONE, action, job })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes of one of every message, as Rust encodes them, which the browser's codec is tested on too.
    fn fixture() -> serde_json::Map<String, serde_json::Value> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../client/src/__tests__/messages.fixture.json");
        let text = std::fs::read_to_string(path).expect("the message fixture");
        serde_json::from_str(&text).expect("the fixture is JSON")
    }

    #[test]
    fn every_server_message_in_the_protocol_is_decoded() {
        for message in MESSAGES {
            for (name, tag) in message.tags {
                if name.starts_with("S_") {
                    assert!(handles(*tag), "{} ({name}) is not decoded", message.name);
                }
            }
        }
    }

    #[test]
    fn the_fixtures_server_messages_decode() {
        let mut decoded = 0;
        for (name, bytes) in fixture() {
            let bytes: Vec<u8> = serde_json::from_value(bytes).expect("a list of bytes");
            let Some(tag) = peek_tag(&bytes) else { continue };
            let from_client = ["input", "ping", "bye", "hands", "aim", "phone", "rtcOut"].contains(&name.as_str());
            if from_client {
                continue;
            }
            assert!(handles(tag), "{name}: tag {tag}");
            assert!(decode_server(&bytes).is_some(), "{name} does not decode");
            decoded += 1;
        }
        assert!(decoded > 20, "only {decoded} server messages in the fixture");
    }

    #[test]
    fn the_input_the_client_sends_is_the_fixtures() {
        let bytes: Vec<u8> = serde_json::from_value(fixture()["ping"].clone()).unwrap();
        assert_eq!(encode_ping(5), bytes);
        let bytes: Vec<u8> = serde_json::from_value(fixture()["bye"].clone()).unwrap();
        assert_eq!(encode_bye(1, 3), bytes);
        let bytes: Vec<u8> = serde_json::from_value(fixture()["aim"].clone()).unwrap();
        assert_eq!(encode_aim(ClientAim { x: -32, y: 41, z: -67, yaw: -15708, pitch: 1200, speed: 1250, ..ClientAim::default() }), bytes);
    }
}
