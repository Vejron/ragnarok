// The trees' impostor atlas left blank, for specs that build trees and never look at their pictures: baking it takes
// seconds, and `quest-trees.spec.ts` and `impostors.spec.ts` check the real one. Import it before a tree is built.
import { emptyAtlas } from '@/render/impostors'
import { adoptTreeAtlas } from '@/render/trees'

adoptTreeAtlas(emptyAtlas())
