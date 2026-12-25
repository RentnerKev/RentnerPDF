/** @jsxImportSource react */
import { expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import { PdfViewerProvider as ReactProvider } from '../../../../react.ts'
import PdfViewer, {
    PdfViewerProvider,
    type PdfViewerProviderProps,
    type PdfViewerToolbarSelectProps,
    type PdfViewerTooltipProps,
} from '../../../../viewer.ts'

function Select({ label, value, options }: PdfViewerToolbarSelectProps) {
    return (
        <button type="button" aria-label={label}>
            {options.find((option) => option.value === value)?.label}
        </button>
    )
}

function Tooltip({
    children,
    label,
    shortcut,
    disabled,
}: PdfViewerTooltipProps) {
    return (
        <span
            data-hint={label}
            data-shortcut={shortcut}
            data-disabled={disabled}
        >
            {children}
        </span>
    )
}

test('exposes labeled controls and shortcuts to an optional viewer tooltip', () => {
    const customized = renderToStaticMarkup(
        <PdfViewer source="/custom.pdf" tooltip={Tooltip} />,
    )
    expect(customized).toContain(
        'data-hint="Search PDF" data-shortcut="Control+F Meta+F F3" data-disabled="true"',
    )
    expect(customized).toContain('aria-label="Search PDF"')
    expect(customized).toContain('data-hint="Page layout"')
    expect(customized).not.toContain(' title=')

    const standard = renderToStaticMarkup(<PdfViewer source="/default.pdf" />)
    expect(standard).toContain('title="Search PDF"')
    expect(standard).toContain('title="Page layout"')
})

test('customizes toolbar contents per viewer while preserving accessible controls and defaults', () => {
    const customized = renderToStaticMarkup(
        <PdfViewer
            source="/custom.pdf"
            toolbarIcons={{ searchButton: <span>Find</span> }}
            toolbarSelect={Select}
            initialPageMode="spread"
            theme="light"
        />,
    )
    expect(customized).toContain('aria-label="Search PDF"')
    expect(customized).toContain('<span>Find</span>')
    expect(customized).toContain('>Print</button>')
    expect(customized).toContain('aria-label="Page layout">Two-page spread')
    expect(customized).toContain('aria-label="Theme">Light')
    expect(customized).not.toContain('role="combobox"')

    const standard = renderToStaticMarkup(<PdfViewer source="/default.pdf" />)
    expect(standard).toContain('>Search</button>')
    expect(standard.match(/role="combobox"/g)).toHaveLength(2)
    expect(standard).toMatch(/aria-label="Page layout"[^>]*>Single page</)
    expect(standard).toMatch(/aria-label="Theme"[^>]*>Auto</)
    // No menu before someone opens it.
    expect(standard).not.toContain('role="listbox"')
})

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
