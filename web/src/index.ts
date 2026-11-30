import { engineVersion as nativeEngineVersion } from './native/binding.generated.js'

/** Returns the version of the native RentnerPDF engine. */
export function engineVersion(): string {
    return nativeEngineVersion()
}
