/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import { PdfViewerProvider as ReactProvider } from '../../react.ts'
import PdfViewer, {
    PdfViewerProvider,
    type PdfViewerProviderProps,
} from '../../viewer.ts'

test('inherits viewer appearance across entries and overrides only defined slots', () => {
    const defaults = {
        theme: 'dark',
        unstyled: true,
        classNames: {
            root: 'outer-root',
            toolbar: 'outer-toolbar',
            button: 'outer-button',
            input: 'outer-input',
        },
    } satisfies Omit<PdfViewerProviderProps, 'children'>
    const html = renderToStaticMarkup(
        <ReactProvider {...defaults}>
            <PdfViewerProvider
                classNames={{ toolbar: 'nested-toolbar', button: undefined }}
            >
                <PdfViewer
                    source="/invoice.pdf"
                    className="extra"
                    classNames={{
                        toolbar: undefined,
                        input: '',
                        nextPageButton: 'local-next',
                    }}
                />
            </PdfViewerProvider>
        </ReactProvider>,
    )
    expect(html).toContain('data-pdf-theme="dark"')
    expect(html).toContain('data-rentnerpdf-viewer="unstyled"')
    expect(html).not.toContain('<style')
    expect(html).toContain('class="extra outer-root"')
    expect(html).toContain('class="nested-toolbar"')
    expect(html).not.toContain('outer-toolbar')
    expect(html).not.toContain('outer-input')
    expect(html).toContain('class="outer-button local-next"')
})

test('a viewer can restore the built-in appearance without affecting siblings', () => {
    const html = renderToStaticMarkup(
        <PdfViewerProvider
            theme="dark"
            unstyled
            classNames={{ root: 'shared' }}
        >
            <PdfViewer
                source="/one.pdf"
                theme="auto"
                unstyled={false}
                classNames={{ root: 'local' }}
            />
            <PdfViewer source="/two.pdf" />
        </PdfViewerProvider>,
    )
    const [local, sibling] = html.match(/<section[^>]*>/g) ?? []
    expect(local).toContain('class="local"')
    expect(local).toContain('data-rentnerpdf-viewer="styled"')
    expect(local).toContain('data-pdf-theme="auto"')
    expect(sibling).toContain('class="shared"')
    expect(sibling).toContain('data-rentnerpdf-viewer="unstyled"')
    expect(sibling).toContain('data-pdf-theme="dark"')
    expect(html.match(/<style>/g)).toHaveLength(1)
})
