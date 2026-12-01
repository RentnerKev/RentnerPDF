// Renders a React document with Node.js through the built package
// (`@rentnerkev/pdf/react` from dist/, resolved as a self-reference): context,
// use() inside Suspense, a data table, a failing component and a timeout.
// The React matrix in ci.yml runs it for every React version it installs.
//
//   bun run build && node .github/scripts/ci/react-smoke.ts
import { readdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import * as React from 'react'
import {
    createContext,
    createElement as h,
    type FunctionComponent,
    type ReactNode,
    Suspense,
    use,
    useContext,
    version,
} from 'react'

type Host = FunctionComponent<
    Record<string, unknown> & { children?: ReactNode }
>

interface PdfReact {
    readonly Document: Host
    readonly Page: Host
    readonly Text: Host
    readonly Table: Host
    renderToPdf(
        element: ReactNode,
        options?: { readonly timeoutMs?: number },
    ): Promise<Uint8Array>
}

// `bun run build` leaves the native binary in web/src/native; the loader's
// documented development override points the built package at it.
const nativeDir = new URL('../../../web/src/native/', import.meta.url)
const binary = readdirSync(nativeDir).find(
    (name) => name.startsWith('rentnerpdf.') && name.endsWith('.node'),
)
if (binary === undefined) throw new Error('run `bun run build` first')
process.env.RENTNERPDF_NATIVE_LIBRARY_PATH ??= fileURLToPath(
    new URL(binary, nativeDir),
)

// A variable specifier: the typecheck does not need a build in dist/.
const specifier = '@rentnerkev/pdf/react'
const { Document, Page, Text, Table, renderToPdf } = (await import(
    specifier
)) as PdfReact

const Accent = createContext('text-black')

function Customer({ name }: { readonly name: Promise<string> }) {
    return h(Text, { className: useContext(Accent) }, use(name))
}

const rows = Array.from({ length: 200 }, (_, index) => ({
    item: `Item ${index}`,
    cents: index * 125,
}))

const invoice = h(
    Accent.Provider,
    { value: 'text-teal-700' },
    h(
        Document,
        { title: 'Smoke test' },
        h(
            Page,
            {},
            h(
                Suspense,
                { fallback: h(Text, {}, 'Loading…') },
                h(Customer, {
                    name: new Promise<string>((resolve) =>
                        setTimeout(() => resolve('ACME GmbH'), 5),
                    ),
                }),
            ),
            h(Table, {
                data: rows,
                columns: [
                    { key: 'item', header: 'Item' },
                    {
                        key: 'cents',
                        header: 'Amount',
                        format: { minorUnits: 2 },
                    },
                ],
            }),
        ),
    ),
)

const pdf = await renderToPdf(invoice)
const header = new TextDecoder('latin1').decode(pdf.subarray(0, 5))
if (header !== '%PDF-') throw new Error(`not a PDF: ${header}`)

function Broken(): ReactNode {
    throw new Error('broken component')
}

const failed = await renderToPdf(
    h(Document, {}, h(Page, {}, h(Suspense, { fallback: 'x' }, h(Broken)))),
).then(
    () => undefined,
    (error: unknown) => error,
)
if (!(failed instanceof Error) || failed.message !== 'broken component') {
    throw new Error('an error inside Suspense must fail the render', {
        cause: failed,
    })
}

const never = new Promise<string>(() => undefined)
const timedOut = await renderToPdf(
    h(Document, {}, h(Page, {}, h(Customer, { name: never }))),
    { timeoutMs: 50 },
).then(
    () => undefined,
    (error: unknown) => error,
)
if (!(timedOut instanceof Error) || !('code' in timedOut)) {
    throw new Error('timeoutMs must fail a render that never finishes', {
        cause: timedOut,
    })
}

// React's development build (19.1+, `captureOwnerStack`): engine errors at
// an IR path carry the owner stack of the element there (Node.js formats it;
// Bun's stacks leave it empty for nested owners).
const ownerStacks =
    process.env.NODE_ENV !== 'production' &&
    typeof Reflect.get(React, 'captureOwnerStack') === 'function'
if (ownerStacks) {
    function Terms() {
        return h(Text, { id: 'terms' }, 'Terms')
    }
    const duplicate = await renderToPdf(
        h(Document, {}, h(Page, {}, h(Text, { id: 'terms' }, 'x'), h(Terms))),
    ).then(
        () => undefined,
        (error: unknown) => error,
    )
    const stack =
        duplicate instanceof Error
            ? Reflect.get(duplicate, 'componentStack')
            : ''
    if (typeof stack !== 'string' || !stack.includes('Terms')) {
        throw new Error(
            'an engine error must carry the owner stack of its element',
            { cause: duplicate },
        )
    }
}

console.log(
    `React ${version} (NODE_ENV=${process.env.NODE_ENV ?? 'unset'}): ${pdf.byteLength} bytes, errors and timeouts reject${ownerStacks ? ', engine errors carry owner stacks' : ''}`,
)
