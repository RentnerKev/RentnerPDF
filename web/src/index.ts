import { nativeBinding } from './native/loader.ts'

/** Returns the version of the native RentnerPDF engine. */
export function engineVersion(): string {
    return nativeBinding().engineVersion()
}
