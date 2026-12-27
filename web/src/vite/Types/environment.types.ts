/** The environment of a plugin hook (Vite 6 and later). */
export interface EnvironmentLike {
    readonly config: { readonly consumer?: 'client' | 'server' }
}
