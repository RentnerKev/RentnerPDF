import type { NativeBinding } from './loader.js'

declare const host: {
    loadLibrary(path: string): NativeBinding
    loadOptionalBinding(target: string): NativeBinding
    loadLocalBinding(target: string): NativeBinding
}

export = host
