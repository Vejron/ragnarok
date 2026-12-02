//! The server's reliable stream, split back into messages: each a 4-byte big-endian length and then
//! that many bytes of MessagePack, in the order the server wrote them (NETWORKING.md). Mirrors
//! `client/src/net/frames.ts`.

/// The largest reliable message accepted, bytes. The biggest is the catch-up of everything destroyed so far.
pub const MAX_FRAME: usize = 4 * 1024 * 1024;

/// The stream announced a message longer than `MAX_FRAME`: it cannot be read on, and the session is dropped.
#[derive(Debug, PartialEq, Eq)]
pub struct FrameError(pub usize);

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "reliable message of {} bytes", self.0)
    }
}

impl std::error::Error for FrameError {}

/// Collects the stream's chunks, of any size, and hands back each message they complete.
#[derive(Default)]
pub struct FrameReader {
    /// Bytes read and not yet part of a message handed back.
    held: Vec<u8>,
}

impl FrameReader {
    /// Adds a chunk and returns every message it completes, in order.
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<Vec<u8>>, FrameError> {
        self.held.extend_from_slice(chunk);
        let mut messages = Vec::new();
        let mut at = 0;
        while self.held.len() >= at + 4 {
            let length = u32::from_be_bytes(self.held[at..at + 4].try_into().expect("four bytes")) as usize;
            if length > MAX_FRAME {
                return Err(FrameError(length));
            }
            if self.held.len() < at + 4 + length {
                break;
            }
            messages.push(self.held[at + 4..at + 4 + length].to_vec());
            at += 4 + length;
        }
        self.held.drain(..at);
        Ok(messages)
    }
}

/// One message behind its 4-byte big-endian length: what `FrameReader` undoes.
pub fn frame(message: &[u8]) -> Vec<u8> {
    let mut framed = Vec::with_capacity(4 + message.len());
    framed.extend_from_slice(&(message.len() as u32).to_be_bytes());
    framed.extend_from_slice(message);
    framed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_split_across_chunks_come_out_whole_and_in_order() {
        let mut stream = frame(b"ab");
        stream.extend(frame(b"cde"));
        stream.extend(frame(b""));
        stream.extend(frame(b"fghij"));
        let mut reader = FrameReader::default();
        let mut out = Vec::new();
        for chunk in stream.chunks(3) {
            out.extend(reader.push(chunk).unwrap());
        }
        assert_eq!(out, vec![b"ab".to_vec(), b"cde".to_vec(), Vec::new(), b"fghij".to_vec()]);
    }

    #[test]
    fn an_absurd_length_is_refused() {
        let mut reader = FrameReader::default();
        assert_eq!(reader.push(&((MAX_FRAME + 1) as u32).to_be_bytes()), Err(FrameError(MAX_FRAME + 1)));
    }
}
