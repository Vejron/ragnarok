import { describe, expect, it, vi } from 'vitest'
import { BoneTable } from '../src/gpu/bones'
import { Geometry } from '../src/scene/geometry'
import { Material } from '../src/scene/material'
import { Node } from '../src/scene/node'
import { InstanceSkin, Skeleton, SkinnedMesh } from '../src/scene/skin'

vi.stubGlobal('GPUBufferUsage', { STORAGE: 128, COPY_DST: 8 })

/** Just enough of a device for the bone table: buffers, and a queue that keeps what was last written. */
function fakeDevice() {
  const device = {
    written: new Float32Array(0),
    /** Each write since `clear`: where in the buffer it went and how long it was, bytes. */
    writes: [] as { offset: number; bytes: number }[],
    get bytes() {
      return device.writes.reduce((sum, w) => sum + w.bytes, 0)
    },
    clear() {
      device.writes.length = 0
    },
    createBuffer: ({ size }: GPUBufferDescriptor) => ({ size, destroy() {} }),
    queue: {
      writeBuffer: (_buffer: unknown, offset: number, data: Float32Array, start: number, length: number) => {
        device.written = data.slice(start, start + length)
        device.writes.push({ offset, bytes: length * 4 })
      },
    },
  }
  return device
}

/** A mesh on `n` bones (three unless told), each moved up by its index in metres. */
function threeBones(n = 3) {
  const bones = Array.from({ length: n }, (_, i) => {
    const bone = new Node()
    bone.position.set(0, i, 0)
    bone.updateWorld()
    return bone
  })
  const inverseBind = new Float32Array(n * 16)
  for (let b = 0; b < n; b++) for (let i = 0; i < 4; i++) inverseBind[b * 16 + i * 5] = 1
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

  it('uploads only the slices written this frame, not the span between them', () => {
    const device = fakeDevice()
    const table = new BoneTable(device as unknown as GPUDevice)
    const near = threeBones()
    const gap = threeBones(200)
    const far = threeBones()
    expect([near, gap, far].map((m) => table.sync(m, 1))).toEqual([0, 3, 203])
    table.flush()
    device.clear()
    // The body between them is not drawn this frame: two writes of three matrices each.
    table.sync(near, 2)
    table.sync(far, 2)
    table.flush()
    expect(device.writes).toEqual([{ offset: 0, bytes: 3 * 64 }, { offset: 203 * 64, bytes: 3 * 64 }])
    expect(table.uploadedBytes).toBe(6 * 64)
    expect(table.uploads).toBe(2)
    device.clear()
    table.flush()
    expect(device.writes).toEqual([])
  })

  it('joins slices written next to each other or nearly, in whatever order they were written', () => {
    const device = fakeDevice()
    const table = new BoneTable(device as unknown as GPUDevice)
    const meshes = [threeBones(), threeBones(), threeBones(10), threeBones(), threeBones(100), threeBones()]
    meshes.forEach((m) => table.sync(m, 1))
    table.flush()
    device.clear()
    // 0..3 and 3..6 touch; 16..19 is 10 matrices on, near enough; 119..122 is 100 on, too far.
    for (const i of [5, 3, 1, 0]) table.sync(meshes[i]!, 2)
    table.flush()
    expect(device.writes).toEqual([{ offset: 0, bytes: 19 * 64 }, { offset: 119 * 64, bytes: 3 * 64 }])
  })

  it('gives the meshes of one cloned body one slice, written once a frame', () => {
    const device = fakeDevice()
    const table = new BoneTable(device as unknown as GPUDevice)
    const model = new Node()
    const body = threeBones()
    for (const bone of body.skeleton.bones) model.add(bone)
    model.add(body)
    model.add(new SkinnedMesh(body.geometry, body.material, body.skeleton))
    const copy = model.clone()
    copy.updateWorld()
    const meshes = copy.children.filter((n): n is SkinnedMesh => n instanceof SkinnedMesh)
    expect(meshes).toHaveLength(2)
    // Each clone was given a skeleton of its own on the same bones.
    expect(meshes[0]!.skeleton).not.toBe(meshes[1]!.skeleton)
    const firsts = meshes.map((m) => table.sync(m, 1))
    expect(firsts[0]).toBe(firsts[1])
    table.flush()
    expect(device.bytes).toBe(3 * 64)
    // The original's own bones are another body.
    expect(table.sync(body, 1)).not.toBe(firsts[0])
  })

  it('keeps a mesh that hides other bones apart from the rest of its body', () => {
    const device = fakeDevice()
    const table = new BoneTable(device as unknown as GPUDevice)
    const body = threeBones()
    const arms = new SkinnedMesh(body.geometry, body.material, new Skeleton([...body.skeleton.bones], body.skeleton.inverseBind))
    arms.hiddenBones = Uint8Array.from([1, 0, 1])
    const a = table.sync(body, 1)
    const b = table.sync(arms, 1)
    expect(a).not.toBe(b)
    table.flush()
    expect(device.bytes).toBe(6 * 64)
    // Shown whole again, it rejoins the body.
    arms.hiddenBones = null
    expect(table.sync(arms, 2)).toBe(a)
  })

  it('gives a mesh whose bones change in number a slice that fits them', () => {
    const device = fakeDevice()
    const table = new BoneTable(device as unknown as GPUDevice)
    const mesh = threeBones()
    const other = threeBones()
    table.sync(mesh, 1)
    table.sync(other, 1)
    const extra = new Node()
    extra.position.set(0, 7, 0)
    extra.updateWorld()
    mesh.skeleton = new Skeleton([...mesh.skeleton.bones, extra], new Float32Array([...mesh.skeleton.inverseBind, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]))
    table.flush()
    device.clear()
    const first = table.sync(mesh, 2)
    table.flush()
    expect(device.bytes).toBe(4 * 64)
    // Bone 3 is 7 m up, in a slice of its own past the other mesh's.
    expect(first).toBe(6)
    expect(device.written[3 * 16 + 13]).toBe(7)
  })

  it('keeps a shared slice while any of its meshes is drawn, and frees it when none is', () => {
    const table = new BoneTable(fakeDevice() as unknown as GPUDevice)
    const body = threeBones()
    const coat = new SkinnedMesh(body.geometry, body.material, new Skeleton([...body.skeleton.bones], body.skeleton.inverseBind))
    const first = table.sync(body, 1)
    table.sync(coat, 1)
    let frame = 2
    for (; frame <= 300; frame++) {
      table.sync(body, frame)
      table.flush()
      table.sweep(frame)
    }
    // The coat went unseen for 300 frames, but its body did not: it is drawn where it was.
    expect(table.sync(coat, frame)).toBe(first)
    for (frame++; frame <= 600; frame++) table.sweep(frame)
    // Neither seen for 300 frames: a new body is given the freed slice.
    const other = threeBones()
    table.sync(other, frame)
    expect(table.sync(threeBones(), frame)).toBe(3)
    expect(table.sync(body, frame)).toBe(6)
  })

  it('uploads the whole table once when it grows', () => {
    const device = fakeDevice()
    const table = new BoneTable(device as unknown as GPUDevice, 4)
    table.sync(threeBones(), 1)
    table.flush()
    device.clear()
    const generation = table.generation
    table.sync(threeBones(), 2)
    expect(table.generation).toBe(generation + 1)
    table.flush()
    expect(device.writes).toEqual([{ offset: 0, bytes: 8 * 64 }])
  })

  it('writes an instance skin only when its version changes, from the top of the table', () => {
    const device = fakeDevice()
    const table = new BoneTable(device as unknown as GPUDevice, 256)
    const skin = new InstanceSkin(2, 10)
    skin.count = 3
    skin.matrices.fill(1)
    const mesh = threeBones()
    expect(table.syncSkin(skin, skin.count, 1)).toBe(256 - 20)
    expect(table.sync(mesh, 1)).toBe(0)
    table.flush()
    expect(device.writes).toEqual([{ offset: 0, bytes: 3 * 64 }, { offset: 236 * 64, bytes: 6 * 64 }])
    device.clear()
    table.syncSkin(skin, skin.count, 2)
    table.flush()
    expect(device.writes).toEqual([])
    skin.needsUpdate()
    table.syncSkin(skin, skin.count, 3)
    table.flush()
    expect(device.writes).toEqual([{ offset: 236 * 64, bytes: 6 * 64 }])
  })
})
