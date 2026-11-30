export interface RootManifest {
    name: string
    version: string
    description: string
    license: string
    repository: { type: string; url: string }
    homepage: string
    bugs: { url: string }
    publishConfig: { access: string; registry: string }
    engines?: Record<string, string>
    napi: { binaryName: string; packageName: string; targets: string[] }
}

export interface NativeTarget {
    /** Rust target triple, for example `x86_64-unknown-linux-musl`. */
    triple: string
    /** napi-rs platform name, for example `linux-x64-musl`. */
    name: string
    os: string
    cpu: string
    libc?: 'glibc' | 'musl'
}

export interface PackageIndexEntry {
    name: string
    version: string
    /** Tarball file name inside the tarball directory. */
    file: string
    manifest: Record<string, unknown>
}
