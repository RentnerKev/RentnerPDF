/** @jsxImportSource react */
// Snippet of docs/usage.md: icons and selects of the viewer's toolbar.
// #region viewer-toolbar
import PdfViewer, {
    type PdfSource,
    type PdfViewerClassNames,
    type PdfViewerToolbarIcons,
} from '@rentnerkev/pdf/viewer'

const classNames = {
    select: 'rounded-full',
    selectMenu: 'rounded-xl bg-white p-2 text-slate-900 shadow-xl',
    selectOption:
        'rounded-lg px-3 data-active:bg-teal-50 aria-selected:text-teal-700',
} satisfies PdfViewerClassNames

const toolbarIcons = {
    printButton: <img src="/icons/print.svg" alt="" width={16} height={16} />,
} satisfies PdfViewerToolbarIcons

export function StyledViewer({ source }: { source: PdfSource }) {
    return (
        <PdfViewer
            source={source}
            classNames={classNames}
            toolbarIcons={toolbarIcons}
        />
    )
}
// #endregion viewer-toolbar
