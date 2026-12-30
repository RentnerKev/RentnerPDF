// Documents that the server renders: the browser does not notice when one of
// them changes, so `vite dev` tells the open pages. Their `<PdfViewer>` and
// `<PdfPreview>` listen with the components in `page/`.
import type * as Root from '../index.ts'
import type * as React from '../react.ts'
import { DOCUMENT_CHANGE } from './page/document-change.ts'
import type {
    DevEnvironmentLike,
    DevEnvironmentsLike,
    ModuleLike,
} from './Types/document-changes.types.ts'

/** Vite asks the plugins about a change first, one environment at a time. */
const SEND_DELAY_MS = 100

/** The entry points that make PDFs. */
const packageEntry = /(['"])@rentnerkev\/pdf(?:\/(?:node|react|signing))?\1/g

/** What a web page imports from them; every other import is for a PDF. */
const pageImports: ReadonlySet<string> = new Set<
    keyof typeof Root | keyof typeof React
>([
    'PdfDownload',
    'PdfPreview',
    'PdfViewer',
    'PdfViewerProvider',
    'RentnerPdfError',
    'createWorkerEngine',
    'formatAmount',
    'numberFormat',
    'serveRenderWorker',
    'usePdf',
    'viewerGerman',
])

/** Whether an import is for a PDF that the application makes there. */
function makesPdf(name: string, consumer: 'client' | 'server'): boolean {
    // A route can answer with the PDF of a received invoice.
    if (name === 'openInvoice') return consumer === 'server'
    return !pageImports.has(name)
}

/** The names that a module imports from the package, without its types. */
export function packageImports(code: string): string[] {
    return [...code.matchAll(packageEntry)].flatMap(({ index }) => {
        const start = Math.max(
            code.lastIndexOf('import', index),
            code.lastIndexOf('export', index),
            0,
        )
        const clause = code.slice(start, index)
        if (/^\w+\s+type\b/.test(clause)) return []
        const names = clause.indexOf('{')
        // `import * as Pdf` and `import()` can use everything.
        if (names === -1) return ['*']
        return clause
            .slice(names + 1, clause.lastIndexOf('}'))
            .split(',')
            .map((name) => name.trim())
            .filter((name) => name !== '' && !name.startsWith('type '))
            .map((name) => name.split(/\s/, 1)[0] ?? '')
    })
}

/** The modules, and all that import them. */
function withUsers(modules: Iterable<ModuleLike>): Set<ModuleLike> {
    const users = new Set(modules)
    for (const module of users)
        for (const importer of module.importers) users.add(importer)
    return users
}

/**
 * Whether a PDF depends on a changed module. One of the module's users makes
 * the PDF: it imports the package for that, or it runs only on the server and
 * hands its data to such a module.
 */
export function belongsToPdf(
    changed: Iterable<ModuleLike>,
    isMaker: (module: ModuleLike) => boolean,
    isOnPage: (module: ModuleLike) => boolean,
): boolean {
    const seen = new Set<ModuleLike>()
    function reachesMaker(module: ModuleLike): boolean {
        if (isMaker(module)) return true
        // The router of an app imports every page and every route.
        if (seen.has(module) || isOnPage(module)) return false
        seen.add(module)
        return [...module.importedModules].some(reachesMaker)
    }
    return [...withUsers(changed)].some(reachesMaker)
}

/** Follows the documents of one development server. */
export function documentChanges() {
    /**
     * The modules that make PDFs, by their ids. A framework can remove the
     * server's part of a module before a page gets it.
     */
    const makers = { client: new Set<string>(), server: new Set<string>() }
    /** Modules of a page with components of a PDF, but none of the page. */
    const components = new Set<string>()
    let environments: DevEnvironmentsLike = {}
    let timer: ReturnType<typeof setTimeout> | undefined

    function pages(): DevEnvironmentLike[] {
        return Object.values(environments).filter(
            ({ config }) => config.consumer === 'client',
        )
    }
    function isOnPage({ id }: ModuleLike): boolean {
        return (
            id !== null &&
            pages().some(({ moduleGraph }) => moduleGraph.getModuleById(id))
        )
    }
    function isMaker({ id }: ModuleLike): boolean {
        return id !== null && (makers.server.has(id) || makers.client.has(id))
    }
    function send(): void {
        for (const { hot } of pages())
            hot.send({ type: 'custom', event: DOCUMENT_CHANGE })
    }

    return {
        /** Starts with the environments of a server. */
        connect(connected: DevEnvironmentsLike): void {
            environments = connected
        },
        /** Remembers what a module of the app imports, there or on a page. */
        read(code: string, id: string, consumer: 'client' | 'server'): void {
            const names = packageImports(code)
            const own = names.filter((name) => makesPdf(name, consumer))
            makers[consumer][own.length > 0 ? 'add' : 'delete'](id)
            if (consumer === 'server') return
            const isComponent =
                own.some((name) => /^[A-Z][a-z]/.test(name)) &&
                !names.some((name) => /^(?:Pdf|usePdf)/.test(name)) &&
                !code.includes('@rentnerkev/pdf/viewer')
            components[isComponent ? 'add' : 'delete'](id)
        },
        /** Tells the pages when a PDF depends on one of the `modules`. */
        change(modules: readonly ModuleLike[]): void {
            if (!belongsToPdf(modules, isMaker, isOnPage)) return
            // The server has the new modules by then.
            clearTimeout(timer)
            timer = setTimeout(send, SEND_DELAY_MS)
        },
        /**
         * The modules of a page to update for a change. Fast Refresh takes the
         * components of a PDF for those of the page and would stop there, but
         * the modules that render the PDF need the new ones.
         */
        updates<Module extends ModuleLike>(
            modules: readonly Module[],
        ): Module[] | undefined {
            const updated = new Set<ModuleLike>(modules)
            for (const module of withUsers(modules))
                if (module.id !== null && components.has(module.id))
                    for (const importer of module.importers)
                        updated.add(importer)
            return updated.size === modules.length
                ? undefined
                : ([...updated] as Module[])
        },
    }
}
