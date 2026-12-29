import { KINDS, kindView } from './index'

/** How many of the models nobody has seen yet are fetched at once: few, so one that is seen gets the line. */
const AT_ONCE = 2
/** A model that did not load is asked for again this long after, while a vehicle of its kind is in sight, ms. */
const RETRY_MS = 5000

type Load = () => Promise<unknown>

/**
 * The models of the vehicle kinds, fetched as they are needed (PERFORMANCE.md#cold-start-load-benchmjs): one that is
 * seen at once (`want`), and the others a few at a time behind the game (`rest`). A vehicle whose model is
 * not here yet is in the game all the same, and is drawn once it is (`Vehicles`).
 */
export class KindModels {
  private readonly here = new Set<Load>()
  private readonly loading = new Map<Load, Promise<void>>()
  private readonly failedAt = new Map<Load, number>()

  /** `loadOf` is what fetches a kind's model; kinds that share a model share the function. */
  constructor(
    private readonly loadOf: (kind: number) => Load | undefined = (kind) => kindView(kind).load,
    private readonly now: () => number = () => performance.now(),
  ) {}

  /** Whether a vehicle of `kind` can be drawn. */
  ready(kind: number): boolean {
    const load = this.loadOf(kind)
    return !load || this.here.has(load)
  }

  /** Fetches the model of `kind` now, unless it is here or on its way. Cheap to call every frame. */
  want(kind: number) {
    const load = this.loadOf(kind)
    if (!load || this.here.has(load) || this.loading.has(load)) return
    const failed = this.failedAt.get(load)
    if (failed === undefined || this.now() - failed >= RETRY_MS) void this.fetch(load)
  }

  /** Fetches every model that is not here yet, `AT_ONCE` at a time, and resolves when each has come or failed. */
  async rest(kinds: readonly number[] = KINDS.map(({ kind }) => kind)) {
    const queue = [...new Set(kinds.map(this.loadOf))].filter((load) => load !== undefined)
    const next = async () => {
      for (let load = queue.shift(); load; load = queue.shift()) {
        if (!this.here.has(load)) await (this.loading.get(load) ?? this.fetch(load))
      }
    }
    await Promise.all(Array.from({ length: AT_ONCE }, next))
  }

  private fetch(load: Load): Promise<void> {
    const done = load().then(
      () => void this.here.add(load),
      (error: unknown) => {
        this.failedAt.set(load, this.now())
        console.warn('a vehicle\'s model did not load', error)
      },
    ).finally(() => this.loading.delete(load))
    this.loading.set(load, done)
    return done
  }
}
