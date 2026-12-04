// What the page keeps across a reload by the development server: the
// selected document and the editor's unsaved text. Stored once in
// sessionStorage just before the reload and read once afterwards.

const key = 'rentnerpdf-playground:reload'

/** Keeps `state` for the next page load of this tab. */
export function keepForReload(state: unknown): void {
    try {
        sessionStorage.setItem(key, JSON.stringify(state))
    } catch {
        // Without storage the page reloads with the first example.
    }
}

/** What the previous page kept for this load, once; the caller validates it. */
export function takeFromReload(): unknown {
    try {
        const stored = sessionStorage.getItem(key)
        sessionStorage.removeItem(key)
        return stored === null ? undefined : (JSON.parse(stored) as unknown)
    } catch {
        return undefined
    }
}
