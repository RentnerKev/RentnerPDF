// The pages of `vite dev` get a `<PdfViewer>` and a `<PdfPreview>` that follow
// changes of the documents. A build has no trace of them.
import { extname } from 'node:path'
import { packageModulePath, packageRoot } from './client-bundle.ts'
import type { ResolveContextLike } from './Types/plugin.types.ts'

/** The modules in `page/` by the entry points that they replace. */
const pageModules: ReadonlyMap<string, string> = new Map([
    ['@rentnerkev/pdf/react', 'react'],
    ['@rentnerkev/pdf/viewer', 'viewer'],
])

/** Finds the modules for the pages of one development server. */
export function pageModuleResolver() {
    /** A module of the app that uses one of them. */
    let user: string | undefined

    /** The module for `source`; `null` leaves it to Vite. */
    return function resolvePageModule(
        context: ResolveContextLike,
        source: string,
        importer: string | undefined,
    ): ReturnType<ResolveContextLike['resolve']> | string | null {
        const isPageModule =
            importer !== undefined &&
            packageModulePath(importer)?.startsWith('vite/page/') === true
        if (isPageModule)
            // They share React and the package with the app, but Vite does not
            // prepare what only a module of `node_modules` imports.
            return /^[./]/.test(source) || user === undefined
                ? null
                : context.resolve(source, user, { skipSelf: true })
        const name = pageModules.get(source)
        if (name === undefined) return null
        user = importer
        return `${packageRoot}vite/page/${name}${extname(import.meta.url)}`
    }
}
