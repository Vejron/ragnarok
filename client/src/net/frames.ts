/** The largest reliable message accepted, bytes. The biggest is the catch-up of everything destroyed so far. */
export const MAX_FRAME = 4 * 1024 * 1024

/** Thrown when the stream is not a sequence of length-prefixed messages, or one is absurdly large. */
export class FrameError extends Error {}

/**
 * Splits the server's reliable stream back into messages: each is a 4-byte big-endian length and
 * then that many bytes, in the order the server wrote them. Chunks arrive at any size. They are kept
 * as they came and each byte is copied once, into the message it belongs to, so a catch-up of
 * megabytes arriving in small chunks costs no more than one arriving whole.
 */
export class FrameReader {
  /** Chunks not yet read, oldest first; the first is read from `offset`. */
  private chunks: Uint8Array[] = []
  private offset = 0
  /** Bytes held in `chunks` past `offset`. */
  private held = 0
  /** The length of the message being waited for, once its header has been read. */
  private wanted: number | null = null

  /** Adds a chunk and returns every message it completes, in order. */
  push(chunk: Uint8Array): Uint8Array[] {
    if (chunk.byteLength > 0) {
      this.chunks.push(chunk)
      this.held += chunk.byteLength
    }
    const messages: Uint8Array[] = []
    for (;;) {
      if (this.wanted === null) {
        if (this.held < 4) break
        const length = new DataView(this.take(4).buffer).getUint32(0, false)
        if (length > MAX_FRAME) throw new FrameError(`reliable message of ${length} bytes`)
        this.wanted = length
      }
      if (this.held < this.wanted) break
      messages.push(this.take(this.wanted))
      this.wanted = null
    }
    return messages
  }

  /** The next `count` bytes, copied out of the chunks, which must hold them. */
  private take(count: number): Uint8Array {
    const out = new Uint8Array(count)
    let filled = 0
    while (filled < count) {
      const chunk = this.chunks[0]!
      const n = Math.min(count - filled, chunk.byteLength - this.offset)
      out.set(chunk.subarray(this.offset, this.offset + n), filled)
      filled += n
      this.offset += n
      if (this.offset === chunk.byteLength) {
        this.chunks.shift()
        this.offset = 0
      }
    }
    this.held -= count
    return out
  }
}

/** One message behind its 4-byte big-endian length: the framing `FrameReader` undoes, in the other direction. */
export function frame(message: Uint8Array): Uint8Array {
  const framed = new Uint8Array(4 + message.byteLength)
  new DataView(framed.buffer).setUint32(0, message.byteLength, false)
  framed.set(message, 4)
  return framed
}
