/** The ranks of a battle (GAME-MODES.md#ranks), from `crates/shared/src/ranks.rs` through `tables.generated.json`. */
import tables from './tables.generated.json'

export interface Rank {
  name: string
  /** The merit it takes. */
  merit: number
}

/** From the lowest, which everyone starts as, to the highest. */
export const RANKS: readonly Rank[] = tables.ranks

/** The index in `RANKS` of what `merit` has earned. */
export const rankOf = (merit: number) => Math.max(0, RANKS.filter((rank) => rank.merit <= merit).length - 1)

/** How far `merit` has come from its rank to the next, 0 to 1: 1 for a general. */
export function towardsNext(merit: number): number {
  const at = rankOf(merit)
  const next = RANKS[at + 1]
  return next ? (merit - RANKS[at]!.merit) / (next.merit - RANKS[at]!.merit) : 1
}
