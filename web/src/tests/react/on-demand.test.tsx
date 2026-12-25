/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import { onDemand } from '../../react/on-demand.ts'
import { PdfPreview } from '../../react/Components/PdfPreview/PdfPreview.ts'

test('the server renders the fallback and loads nothing', () => {
    let loads = 0
    const Part = onDemand<{ fallback?: string }>(async () => {
        loads++
        return () => 'loaded'
    })
    expect(renderToStaticMarkup(<Part fallback="waiting" />)).toBe('waiting')
    expect(renderToStaticMarkup(<Part />)).toBe('')
    expect(loads).toBe(0)
})

test('the live preview starts with its fallback', () => {
    const preview = (
        <PdfPreview
            input={1}
            render={() => Promise.reject(new Error('rendered on the server'))}
            fallback={<p>One moment</p>}
        />
    )
    expect(renderToStaticMarkup(preview)).toBe('<p>One moment</p>')
})

function render() {
    return new Uint8Array()
}
function engine() {
    return Promise.reject(new Error('rendered on the server'))
}

// Next.js renders client components with its own React, while a package of
// `serverExternalPackages` gets the one from node_modules. Every hook fails
// there, so this calls the component without a renderer.
test('a server whose React is another one shows the fallback of a preview', () => {
    const fallback = 'One moment'
    expect(PdfPreview({ input: 1, render, fallback })).toBe(fallback)
    expect(PdfPreview({ document: null, engine, fallback })).toBe(fallback)
})
