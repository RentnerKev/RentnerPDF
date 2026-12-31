// `@rentnerkev/pdf/react` (D-09): React components with the same names and
// props as the own JSX runtime's, rendered with the app's own `react` and
// `react-dom` (optional peer dependencies) through `renderToPdf`, and the
// canvas viewer `PdfViewer`. `usePdf`, `PdfPreview` and `PdfDownload` render in
// the browser; they are experimental and exempt from SemVer in 1.x until
// promoted.
export {
    Anchor,
    ButtonField,
    Cell,
    CheckboxField,
    Document,
    Footer,
    Header,
    Image,
    Keep,
    Link,
    List,
    ListField,
    ListItem,
    Marker,
    Note,
    Page,
    PageBreak,
    PageNumber,
    PageReference,
    QrCode,
    RadioField,
    Row,
    SelectField,
    Svg,
    Table,
    Text,
    TextField,
    TocEntry,
    TotalPages,
    View,
} from './react/components.ts'
export {
    InvoiceAmount,
    InvoiceDate,
    InvoiceLines,
    InvoiceNotes,
    InvoiceParty,
    InvoicePaymentCode,
    InvoicePaymentTerms,
    InvoiceReferences,
    InvoiceTitle,
    InvoiceTotals,
} from './react/invoice-components.ts'
export { InvoiceDocument } from './react/invoice-document.ts'
export type {
    EInvoiceOptions,
    InvoiceAmountProps,
    InvoiceComponentProps,
    InvoiceDateProps,
    InvoicePartyProps,
    InvoicePaymentTermsProps,
    InvoiceTableProps,
    InvoiceTotalsProps,
} from './invoice/Types/presentation.types.ts'
export type {
    InvoiceDocumentClassNames,
    InvoiceDocumentProps,
} from './invoice/Types/invoice-document.types.ts'
export {
    renderToPdf,
    renderToPdfDetailed,
    renderToPreview,
} from './react/render.ts'
export { pdfResponse } from './react/pdf-response.ts'
export { previewResponse } from './react/preview-response.ts'
export { formatAmount, numberFormat } from './ir/number-format.ts'
export { PdfDownload } from './react/Components/PdfDownload/PdfDownload.ts'
export { PdfPreview } from './react/Components/PdfPreview/PdfPreview.ts'
export { PdfViewer } from './react/Components/PdfViewer/PdfViewer.tsx'
export { PdfViewerProvider } from './react/Components/PdfViewer/PdfViewerProvider.tsx'
export { viewerGerman } from './react/Components/PdfViewer/viewer-german.ts'
export { usePdf } from './react/Hooks/usePdf.ts'
export type { PdfDownloadProps } from './react/Components/PdfDownload/Types/pdf-download.types.ts'
export type {
    PdfLivePreviewProps,
    PdfPreviewElement,
    PdfPreviewOptions,
    PdfPreviewProps,
} from './react/Components/PdfPreview/Types/live-preview.types.ts'
export type {
    PreviewAnswer,
    PreviewRender,
    PreviewRenderOptions,
} from './preview/Types/session.types.ts'
export type {
    PdfDocumentInput,
    PdfPreviewRenderer,
    PdfRenderer,
    PdfRendererSource,
    PdfStatus,
    UsePdfOptions,
    UsePdfResult,
    UsePdfState,
} from './react/Types/preview.types.ts'
export type {
    PdfViewerProps,
    PdfViewerProviderProps,
    PdfViewerTheme,
    PdfViewerSidebarTab,
    PdfViewerPageMode,
    PdfViewerClassNames,
    PdfViewerPart,
    PdfViewerToolbarIcons,
    PdfViewerToolbarOptions,
    PdfViewerToolbarSelectProps,
    PdfViewerTooltipProps,
} from './react/Components/PdfViewer/Types/viewer.types.ts'
export type {
    PdfViewerCodeNames,
    PdfViewerLanguage,
    PdfViewerTexts,
    PdfViewerUnitName,
} from './react/Components/PdfViewer/Types/viewer-language.types.ts'
export type {
    PdfRequestOptions,
    PdfResponseBody,
    PdfResponseOptions,
} from './engine/Types/pdf-response.types.ts'
export type {
    RenderToPdfOptions,
    RenderToPreviewOptions,
} from './react/Types/render.types.ts'
export type {
    AnchorProps,
    AttachmentAttributes,
    BookmarkInput,
    ButtonFieldProps,
    CellProps,
    CellRole,
    CheckboxFieldProps,
    DataTableProps,
    DocumentProps,
    FieldAttributes,
    FieldClassNames,
    FieldLabelAttributes,
    FooterProps,
    HeaderProps,
    HeadingRole,
    ImageProps,
    ImageRole,
    KeepProps,
    LabeledRunningTotals,
    LinkProps,
    ListAttributes,
    ListFieldProps,
    ListItemAttributes,
    ListItemProps,
    ListProps,
    MarkerAssignment,
    MarkerProps,
    NoteAttributes,
    NoteProps,
    NumberTableColumn,
    PageBreakProps,
    PageNumberProps,
    PageReferenceProps,
    PageProps,
    PageVariantName,
    PageVariantProps,
    QrCodeProps,
    RadioChoiceProps,
    RadioFieldProps,
    RadioGroupProps,
    RowProps,
    RunningTotalsInput,
    SelectFieldProps,
    SvgProps,
    TableCellValue,
    TableColumn,
    TableProps,
    TableRole,
    TextFieldProps,
    TextMarkerAssignment,
    TextProps,
    TextRole,
    TextTableColumn,
    TocEntryProps,
    TotalPagesProps,
    ViewProps,
    ViewRole,
} from './components/Types/props.types.ts'
// The IR types the props use, as in the main entry.
export type {
    Dir,
    FacturX,
    InitialView,
    FacturXLevel,
    FieldOption,
    HeaderScope,
    MarkerSelect,
    NumberFormat,
    Orientation,
    PageNumberFormat,
    PageNumbering,
    PageScope,
    PageSize,
    Relationship,
    RunningTotals,
    Standard,
    Style,
    StyleLength,
    TableTotals,
    TextAlign,
    XmpProperty,
    XmpSchema,
    XmpValue,
} from './ir/ir.generated.ts'
export type { QrErrorCorrection } from './qr/Types/qr.types.ts'
