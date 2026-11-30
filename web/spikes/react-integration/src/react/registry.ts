import { createContext, use } from 'react'
import type { RenderRegistry } from '../ir/registry.ts'

/** Per-render registry, provided by `renderToMarkup()`. */
export const RegistryContext = createContext<RenderRegistry | null>(null)

export function useRegistry(component: string): RenderRegistry {
    const registry = use(RegistryContext)
    if (registry === null) {
        throw new Error(
            `<${component}> must be rendered through renderToPdf() (no RentnerPDF registry found)`,
        )
    }
    return registry
}
