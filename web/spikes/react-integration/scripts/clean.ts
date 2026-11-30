import { rm } from 'node:fs/promises'
import path from 'node:path'
import { spikeRoot } from './build.ts'

/**
 * Removes the spike's build outputs: the Node bundles in `dist/` and the
 * dedicated Cargo target directory `core/target/spikes/react-integration`.
 * `node_modules/` stays; delete it manually if needed.
 */
await rm(path.join(spikeRoot, 'dist'), { recursive: true, force: true })
await rm(
    path.resolve(spikeRoot, '../../../core/target/spikes/react-integration'),
    {
        recursive: true,
        force: true,
    },
)
console.log('Removed dist/ and core/target/spikes/react-integration')
