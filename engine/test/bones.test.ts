import { describe, expect, it, vi } from 'vitest'
import { BoneTable } from '../src/gpu/bones'
import { Geometry } from '../src/scene/geometry'
import { Material } from '../src/scene/material'
import { Node } from '../src/scene/node'
import { Skeleton, SkinnedMesh } from '../src/scene/skin'

vi.stubGlobal('GPUBufferUsage', { STORAGE: 128, COPY_DST: 8 })

/** Just enough of a device for the bone table: buffers, and a queue that keeps what was last written. */
function fakeDevice() {
  const device = {
    written: new Float32Array(0),
    createBuffer: ({ size }: GPUBufferDescriptor) => ({ size, destroy() {} }),
    queue: {
      writeBuffer: (_buffer: unknown, _offset: number, data: Float32Array, start: number, length: number) => {
        device.written = data.slice(start, start + length)
      },
    },
  }
  return device
}

/** A mesh on three bones, each moved up by its index in metres. */
function threeBones() {
  const bones = [0, 1, 2].map((i) => {
    const bone = new Node()
    bone.position.set(0, i, 0)
    bone.updateWorld()
    return bone
  })
  const inverseBind = new Float32Array(48)
  for (let b = 0; b < 3; b++) for (let i = 0; i < 4; i++) inverseBind[b * 16 + i * 5] = 1
  return new SkinnedMesh(new Geometry({ positions: new Float32Array(3) }), new Material(), new Skeleton(bones, inverseBind))
}

describe('the bone table', () => {
  it('carries whether the camera sees each bone in its matrix, and keeps the rest of the matrix as it was', () => {
    const device = fakeDevice()
    const table = new BoneTable(device as unknown as GPUDevice)
    const mesh = threeBones()
    mesh.hiddenBones = Uint8Array.from([1, 0, 1])
    table.sync(mesh, 1)
    table.flush()
    const hidden = [0, 1, 2].map((b) => device.written[b * 16 + 3])
    expect(hidden).toEqual([1, 0, 1])
    // The translation is untouched: bone 2 is 2 m up.
    expect(device.written[2 * 16 + 13]).toBe(2)
    mesh.hiddenBones = null
    table.sync(mesh, 2)
    table.flush()
    expect([0, 1, 2].map((b) => device.written[b * 16 + 3])).toEqual([0, 0, 0])
  })

  it('gives a clone of a skinned mesh the bones its original hides', () => {
    const mesh = threeBones()
    mesh.hiddenBones = Uint8Array.from([0, 1, 0])
    const copy = mesh.clone() as SkinnedMesh
    expect(copy.hiddenBones).toEqual(mesh.hiddenBones)
  })
})
