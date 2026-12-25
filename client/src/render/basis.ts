import type { LevelData } from '@ragnarok/engine'

/** What `basis.generated.wasm` exports (`tools/basis/transcoder.cpp`). */
interface Transcoder {
  memory: WebAssembly.Memory
  _initialize: () => void
  room: (bytes: number) => number
  open: () => number
  width: () => number
  height: () => number
  unpack: (level: number, blocks: number) => number
  unpacked: () => number
}

/** What its C library asks for: it writes nothing, so its files do nothing. */
const IDLE = { fd_close: () => 0, fd_write: () => 0, fd_seek: () => 0 }

/** Starts the transcoder from its wasm, to unpack one KTX2 file after another. */
export async function openBasis(wasm: BufferSource): Promise<(file: Uint8Array, blocks: boolean) => LevelData> {
  const { instance } = await WebAssembly.instantiate(wasm, { env: { emscripten_notify_memory_growth: () => {} }, wasi_snapshot_preview1: IDLE })
  const basis = instance.exports as unknown as Transcoder
  basis._initialize()
  return (file, blocks) => unpack(basis, file, blocks)
}

/** A two-channel KTX2 with every level of detail, as BC5 `blocks` for a GPU that reads them, or as plain texels. */
function unpack(basis: Transcoder, file: Uint8Array, blocks: boolean): LevelData {
  const room = basis.room(file.length)
  // The memory is a new buffer once it has grown, so it is looked up each time.
  new Uint8Array(basis.memory.buffer, room, file.length).set(file)
  const count = basis.open()
  if (!count) throw new Error('not a two-channel ETC1S KTX2')
  const levels = Array.from({ length: count }, (_, level) => {
    const size = basis.unpack(level, blocks ? 1 : 0)
    if (!size) throw new Error(`could not unpack level ${level}`)
    return new Uint8Array(basis.memory.buffer, basis.unpacked(), size).slice()
  })
  return { format: blocks ? 'bc5-rg-unorm' : 'rg8unorm', levels, width: basis.width(), height: basis.height() }
}
