/**
 * Prints every class Tailwind CSS IntelliSense would suggest (one per line),
 * for the Rust coverage report:
 *
 *     bun run coverage:classes | cargo run --example classify
 *
 * (cargo runs in core/spikes/classname-tailwind.)
 */
import { loadDesignSystem } from '../src/design-system.ts'

const designSystem = await loadDesignSystem()
const names = designSystem.getClassList().map(([name]) => name)
await Bun.write(Bun.stdout, `${names.join('\n')}\n`)
