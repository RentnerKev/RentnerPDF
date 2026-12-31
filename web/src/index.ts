export {
    Anchor,
    Cell,
    Document,
    Footer,
    Header,
    Image,
    Keep,
    Link,
    List,
    ListItem,
    Marker,
    Note,
    Page,
    PageBreak,
    PageNumber,
    PageReference,
    QrCode,
    Svg,
    Row,
    Table,
    Text,
    TocEntry,
    TotalPages,
    View,
} from './components/components.ts'
export {
    ButtonField,
    CheckboxField,
    ListField,
    RadioField,
    SelectField,
    TextField,
} from './components/form-fields.ts'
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
} from './components/invoice-components.ts'
export {
    InvoiceDocument,
    invoiceDocument,
} from './components/invoice-document.ts'
export type {
    AnchorAttributes,
    AnchorProps,
    AttachmentAttributes,
    BookmarkInput,
    BoxAttributes,
    ButtonFieldProps,
    CellAttributes,
    CellProps,
    CellRole,
    CheckboxFieldProps,
    DatasetAttributes,
    DataTableAttributes,
    DataTableProps,
    DocumentAttributes,
    DocumentProps,
    FieldAttributes,
    FieldClassNames,
    FieldLabelAttributes,
    FooterProps,
    FormFieldAttributes,
    HeaderProps,
    HeadingRole,
    ImageAttributes,
    ImageProps,
    ImageRole,
    KeepAttributes,
    KeepProps,
    LabeledRunningTotals,
    LinkAttributes,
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
    NavigationAttributes,
    PageAttributes,
    PageBreakProps,
    PageNumberProps,
    PageReferenceProps,
    PageProps,
    PageRegionProps,
    PageVariantName,
    PageVariantProps,
    QrCodeProps,
    RadioChoiceProps,
    RadioFieldProps,
    RadioGroupProps,
    SelectFieldProps,
    SvgAttributes,
    SvgProps,
    RowAttributes,
    RowProps,
    RunningTotalsInput,
    NumberTableColumn,
    TableAttributes,
    TableBaseAttributes,
    TableCellInput,
    TableCellValue,
    TableColumn,
    TableColumnBase,
    TableColumnKey,
    TableColumnLayout,
    TableProps,
    TableRole,
    TextAttributes,
    TextFieldProps,
    TextTableColumn,
    TextMarkerAssignment,
    TextProps,
    TextRole,
    TextValue,
    TocEntryProps,
    TotalPagesProps,
    ViewAttributes,
    ViewProps,
    ViewRole,
} from './components/Types/props.types.ts'
export type { QrErrorCorrection } from './qr/Types/qr.types.ts'
export { createEngine } from './engine/create-engine.ts'
export { configurePdf } from './engine/pdf-config.ts'
export type { PdfConfig } from './engine/Types/pdf-config.types.ts'
export { createInvoice } from './invoice/create-invoice.ts'
export {
    createCorrection,
    createCreditNote,
} from './invoice/follow-up-invoice.ts'
export { loadInvoiceValidation } from './invoice/generated-xml-validation.ts'
export { invoiceToXml } from './invoice/invoice-to-xml.ts'
export { validateInvoice } from './invoice/validation.ts'
export type {
    InvoiceError,
    InvoiceErrorOptions,
} from './invoice/Types/invoice-error.types.ts'
export type {
    Invoice,
    InvoiceAddress,
    InvoiceAllowance,
    InvoiceAllowanceInput,
    InvoiceChanges,
    InvoiceCharge,
    InvoiceChargeInput,
    InvoiceContact,
    InvoiceCreditTransferInput,
    InvoiceDecimalInput,
    InvoiceDelivery,
    InvoiceDirectDebitInput,
    InvoiceElectronicAddress,
    InvoiceInput,
    InvoiceIssue,
    InvoiceLine,
    InvoiceLineAllowance,
    InvoiceLineAllowanceInput,
    InvoiceLineCharge,
    InvoiceLineChargeInput,
    InvoiceLineInput,
    InvoicePartyInput,
    InvoicePaymentInput,
    InvoicePeriod,
    InvoicePrecedingInvoice,
    InvoiceProfile,
    InvoiceStandardId,
    InvoiceTax,
    InvoiceTaxCategory,
    InvoiceTaxInput,
    InvoiceTaxName,
    InvoiceTaxShorthand,
    InvoiceTaxSubtotal,
    InvoiceType,
    InvoiceValidationLoadOptions,
    InvoiceValidationOptions,
    InvoiceXmlFormat,
    InvoiceXmlOptions,
} from './invoice/Types/invoice.types.ts'
export type {
    InvoiceUnit,
    InvoiceUnitCode,
} from './invoice/Types/unit-code.types.ts'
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
export { openInvoice } from './invoice/open-invoice.ts'
export type {
    InvoiceProblem,
    InvoiceProblemCode,
    InvoiceSource,
    OpenedInvoice,
    OpenInvoiceOptions,
    ReceivedInvoicePdfOptions,
    ReceivedInvoiceValidation,
} from './invoice/Types/open-invoice.types.ts'
export type {
    ReceivedInvoice,
    ReceivedInvoiceAddress,
    ReceivedInvoiceAllowance,
    ReceivedInvoiceContact,
    ReceivedInvoiceDelivery,
    ReceivedInvoiceId,
    ReceivedInvoiceLine,
    ReceivedInvoiceLineAllowance,
    ReceivedInvoiceParty,
    ReceivedInvoicePayment,
    ReceivedInvoicePeriod,
    ReceivedInvoicePrecedingInvoice,
    ReceivedInvoiceTax,
    ReceivedInvoiceTaxSubtotal,
    ReceivedInvoiceTotalTax,
    ReceivedInvoiceTotals,
} from './invoice/Types/received-invoice.types.ts'
export { readXmlInvoice } from './invoice/read-xml-invoice.ts'
export { renderXmlInvoice } from './invoice/render-xml-invoice.ts'
export type { XmlInvoiceRenderOptions } from './invoice/Types/render-xml-invoice.types.ts'
export { validateXmlInvoice } from './invoice/validate-xml-invoice.ts'
export { createXmlInvoiceReport } from './invoice/xml-invoice-report.ts'
export type {
    XmlInvoiceReport,
    XmlInvoiceReportOptions,
} from './invoice/Types/xml-invoice-report.types.ts'
export type {
    XmlInvoiceFinding,
    XmlInvoiceRuleSet,
    XmlInvoiceUnchecked,
    XmlInvoiceValidation,
    XmlInvoiceValidationReport,
} from './invoice/Types/xml-invoice-validation.types.ts'
export type {
    XmlInvoice,
    XmlInvoiceAddress,
    XmlInvoiceAllowanceCharge,
    XmlInvoiceAmount,
    XmlInvoiceBinaryObject,
    XmlInvoiceClassification,
    XmlInvoiceContact,
    XmlInvoiceCreditTransfer,
    XmlInvoiceDate,
    XmlInvoiceDelivery,
    XmlInvoiceDirectDebit,
    XmlInvoiceIdentifier,
    XmlInvoiceItem,
    XmlInvoiceItemAttribute,
    XmlInvoiceLimits,
    XmlInvoiceLine,
    XmlInvoiceLocation,
    XmlInvoiceNote,
    XmlInvoiceParty,
    XmlInvoicePayment,
    XmlInvoicePaymentCard,
    XmlInvoicePaymentMeans,
    XmlInvoicePeriod,
    XmlInvoicePrecedingInvoice,
    XmlInvoicePrice,
    XmlInvoiceProfile,
    XmlInvoiceQuantity,
    XmlInvoiceReading,
    XmlInvoiceReadOptions,
    XmlInvoiceSource,
    XmlInvoiceSupportingDocument,
    XmlInvoiceSyntax,
    XmlInvoiceTax,
    XmlInvoiceTaxSubtotal,
    XmlInvoiceTotals,
    XmlInvoiceValue,
} from './invoice/Types/xml-invoice.types.ts'
export { RentnerPdfError } from './engine/errors.ts'
export {
    exportPages,
    getInvoiceFile,
    mergePdfs,
    render,
    renderDetailed,
    renderPreview,
    renderToStream,
} from './engine/render.ts'
export { pdfResponse } from './engine/pdf-response.ts'
export type {
    PdfRequestOptions,
    PdfResponseBody,
    PdfResponseOptions,
} from './engine/Types/pdf-response.types.ts'
export { previewResponse } from './engine/preview-response.ts'
export type {
    PreviewDocument,
    PreviewHttpRequest,
    PreviewResponseOptions,
} from './engine/Types/preview-response.types.ts'
export type { StandardSchema } from './engine/Types/standard-schema.types.ts'
export type {
    BackendChoice,
    BackendName,
} from './engine/Types/backend.types.ts'
export type {
    CacheOptions,
    Engine,
    EngineOptions,
    FontFallbackRule,
    FontSource,
    RenderInput,
} from './engine/Types/engine.types.ts'
export type {
    GetInvoiceFileOptions,
    InvoiceFile,
} from './engine/Types/invoice-file.types.ts'
export type { Limits, LimitsInput } from './engine/Types/limits.types.ts'
export type {
    PdfEncryption,
    PdfPermissions,
} from './engine/Types/encryption.types.ts'
export type {
    ExportPagesOptions,
    MergePdfsOptions,
    MergeSource,
    PageRotation,
    PageSelection,
} from './engine/Types/page-export.types.ts'
export type {
    BatchFailed,
    BatchOptions,
    BatchProgress,
    BatchRendered,
    BatchResult,
    BatchWarning,
    EngineStats,
    PreviewOptions,
    RenderOptions,
    RenderProgress,
    RenderStage,
} from './engine/Types/render-options.types.ts'
export type {
    RentnerPdfErrorCode,
    RentnerPdfErrorOptions,
} from './engine/Types/errors.types.ts'
export type {
    ImageDiagnostic,
    ImageEmbedding,
    PdfBytes,
    RenderResult,
    RenderWarning,
    RentnerPdfWarningCode,
    WrapDiagnostic,
    WrapReason,
} from './engine/Types/render-result.types.ts'
export {
    anchor,
    cell,
    document,
    formField,
    image,
    keep,
    link,
    marker,
    note,
    page,
    pageBreak,
    pageNumber,
    pageReference,
    qrCode,
    svg,
    row,
    table,
    text,
    type TextInput,
    list,
    listItem,
    tocEntry,
    totalPages,
    view,
} from './ir/factories.ts'
export { formatAmount, numberFormat } from './ir/number-format.ts'
/** IR types generated from the Rust engine (`ir.Document`, `ir.Node`, …). */
export type * as ir from './ir/ir.generated.ts'
// The IR types that component props use, so props can be typed without
// the `ir` namespace.
export type {
    Dir,
    FacturX,
    FacturXLevel,
    FieldOption,
    FormField,
    FormRect,
    HeaderScope,
    Hyphenation,
    InitialLayout,
    InitialSidebar,
    InitialView,
    InitialZoom,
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
export type {
    AttachmentInput,
    AttachmentSource,
    BackgroundSource,
    CellNodeInput,
    DocumentInput,
    FileSource,
    ImageNodeInput,
    ImageSource,
    LetterheadInput,
    LetterheadSource,
    NodeInput,
    PageInput,
    PageVariantInput,
    PdfSource,
    SvgNodeInput,
    SvgSource,
    RowNodeInput,
    TableColumnInput,
    TableNodeInput,
    ViewNodeInput,
} from './ir/Types/input.types.ts'
export { file } from './ir/file-source.ts'
export { IR_VERSION } from './ir/version.ts'
export { createContext, useContext } from './jsx/context.ts'
export {
    createClassicElement as createElement,
    Fragment,
    isElement,
} from './jsx/element.ts'
export { renderToIr, renderToIrSync } from './jsx/evaluate.ts'
export type {
    Context,
    Provider,
    ProviderProps,
} from './jsx/Types/context.types.ts'
// The config object for tailwind-merge's `extendTailwindMerge`, without a
// dependency on tailwind-merge.
export { isLineCount, rentnerPdfMergeConfig } from './tailwind/merge-config.ts'
export type {
    ClassDefinition,
    ClassValidator,
    RentnerPdfClassGroupId,
    RentnerPdfMergeConfig,
} from './tailwind/Types/merge-config.types.ts'
export { DEFAULT_THEME_SCOPES, themeFromCss } from './theme/theme-from-css.ts'
export type {
    Theme,
    ThemeFromCssOptions,
    ThemeInput,
    ThemeStylesheet,
    ThemeVariables,
} from './theme/Types/theme.types.ts'
export type {
    Component,
    Key,
    PdfElement,
    PdfNode,
    SourceLocation,
} from './jsx/Types/element.types.ts'
export type { WasmModuleSource } from './wasm/Types/binding.types.ts'
// The WebAssembly engine in a Web Worker for browsers: `createWorkerEngine`
// runs on the page, `serveRenderWorker` inside the worker module. Neither
// touches browser APIs when the module loads. Experimental: the API and its
// protocol are exempt from SemVer in 1.x until promoted.
export { createWorkerEngine } from './worker/client.ts'
export { serveRenderWorker } from './worker/serve.ts'
export type {
    RenderWorkerEvent,
    RenderWorkerPort,
    WorkerEngine,
    WorkerEngineOptions,
} from './worker/Types/worker-engine.types.ts'
