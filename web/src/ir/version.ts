/** IR version written by this package; must match `rentnerpdf::ir::IR_VERSION`. */
export const IR_VERSION = 0

/**
 * Refuses an engine binding that reads another IR version than this
 * package writes (a stale or mismatched install), before it renders
 * anything (04 – Architecture, "IR versioning").
 */
export function assertIrVersion(engine: string, version: number): void {
    if (version !== IR_VERSION) {
        throw new Error(
            `the ${engine} engine reads IR version ${version}, but this package writes version ${IR_VERSION}; install the same version of @rentnerkev/pdf and its engine packages`,
        )
    }
}
