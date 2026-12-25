// S14, React: the S2 invoice and the S4/S12 ledgers of the RentnerPDF
// adapter as React components from `@rentnerkev/pdf/react`, rendered with
// `renderToPdf` (react-dom/static, then the engine's markup parser). The
// elements come from React's automatic runtime (`react/jsx-runtime`), as
// compiled JSX does, and React runs its production build like a server.
import { createRequire } from 'node:module'
import { pathToFileURL } from 'node:url'
import { localBuild, missingBuildMessage } from '../lib/local-build.ts'
import type { Scenario } from '../scenarios/Types/scenario.types.ts'
import {
    type Build,
    type HostName,
    invoiceDocument,
    ledgerDocument,
    type Logo,
} from './rentnerpdf-documents.ts'
import type { Adapter } from './Types/adapter.types.ts'

/** A React element; the adapter only passes them on. */
type ReactElement = object

type ReactComponent = (props: never) => unknown

/** The part of `@rentnerkev/pdf/react` this adapter uses. */
type RentnerPdfReact = Record<HostName, ReactComponent> & {
    renderToPdf(
        element: ReactElement,
        options: { readonly engine: object },
    ): Promise<Uint8Array>
}

interface RentnerPdf {
    createEngine(options: {
        fonts: readonly Uint8Array[]
        defaultFont?: boolean
    }): Promise<object>
}

/** `react/jsx-runtime`: `jsxs` for static children arrays. */
interface ReactJsxRuntime {
    readonly jsx: (type: unknown, props: object) => ReactElement
    readonly jsxs: (type: unknown, props: object) => ReactElement
}

async function load(): Promise<{
    pdf: RentnerPdf
    react: RentnerPdfReact
    runtime: ReactJsxRuntime
}> {
    const build = localBuild()
    if (!build?.react) throw new Error(missingBuildMessage)
    process.env.RENTNERPDF_NATIVE_LIBRARY_PATH ??= build.native
    // Servers run React's production build (05 – API, D-09).
    process.env.NODE_ENV ??= 'production'
    // The React that dist/react.js resolves, so elements and hooks share it.
    const runtimePath = createRequire(build.react).resolve('react/jsx-runtime')
    const [pdf, react, runtime] = await Promise.all([
        import(pathToFileURL(build.entry).href),
        import(pathToFileURL(build.react).href),
        import(pathToFileURL(runtimePath).href),
    ])
    return {
        pdf: pdf as RentnerPdf,
        react: react as RentnerPdfReact,
        runtime: runtime as ReactJsxRuntime,
    }
}

/** `h` for React: what compiled JSX calls. */
function reactBuild(
    react: RentnerPdfReact,
    { jsx, jsxs }: ReactJsxRuntime,
): Build<ReactElement> {
    return (name, props) =>
        Array.isArray(props.children)
            ? jsxs(react[name], props)
            : jsx(react[name], props)
}

export const rentnerPdfReactAdapter: Adapter = {
    setup: async (assets) => {
        const { pdf, react, runtime } = await load()
        const engine = await pdf.createEngine({
            fonts: [assets.fonts.regular.bytes, assets.fonts.bold.bytes],
            defaultFont: false,
        })
        const h = reactBuild(react, runtime)
        // Components, so the trees are built inside React's render.
        function Invoice({
            view,
        }: {
            view: Parameters<typeof invoiceDocument>[1]
        }) {
            return invoiceDocument(h, view, assets.logo satisfies Logo)
        }
        function Ledger({
            scenario,
        }: {
            scenario: Parameters<typeof ledgerDocument>[1]
        }) {
            return ledgerDocument(h, scenario)
        }
        function element(scenario: Scenario): ReactElement {
            switch (scenario.kind) {
                case 'invoice':
                    return runtime.jsx(Invoice, { view: scenario.view })
                case 'table':
                    return runtime.jsx(Ledger, { scenario })
                default:
                    throw new Error(
                        `S14 authoring paths cover S2, S4 and S12, not ${scenario.id}`,
                    )
            }
        }
        return {
            render: async (scenario) =>
                react.renderToPdf(element(scenario), { engine }),
        }
    },
}
