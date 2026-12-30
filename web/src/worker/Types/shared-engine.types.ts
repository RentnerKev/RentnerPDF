import type { ConfiguredEngine } from '../../engine/Types/pdf-config.types.ts'
import type { WorkerEngine } from './worker-engine.types.ts'

/** The engine of the page. */
export interface SharedEngine extends ConfiguredEngine<WorkerEngine> {
    /** How many renders wait for it or run. */
    renders: number
}
