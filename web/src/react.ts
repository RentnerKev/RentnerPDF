// `@rentnerkev/pdf/react` (D-09): React components with the same names and
// props as the own JSX runtime's, rendered with the app's own `react` and
// `react-dom` (optional peer dependencies) through `renderToPdf`, and the
// browser preview helpers `usePdf` and `PdfPreview`.
export {
    Anchor,
    Cell,
    Document,
    Image,
    Keep,
    Link,
    Marker,
    Page,
    PageBreak,
    PageNumber,
    Row,
    Svg,
    Table,
    Text,
    TotalPages,
    View,
} from './react/components.ts'
export { renderToPdf, renderToPdfDetailed } from './react/render.ts'
export { PdfPreview } from './react/pdf-preview.ts'
export { usePdf } from './react/use-pdf.ts'
export type {
    PdfPreviewProps,
    PdfRenderer,
    PdfRendererSource,
    PdfStatus,
    UsePdfOptions,
    UsePdfResult,
    UsePdfState,
} from './react/Types/preview.ts'
export type { RenderToPdfOptions } from './react/Types/render.ts'
export type {
    AnchorProps,
    AttachmentAttributes,
    BookmarkInput,
    CellProps,
    DataTableProps,
    DocumentProps,
    ImageProps,
    KeepProps,
    LinkProps,
    MarkerAssignment,
    MarkerProps,
    NumberTableColumn,
    PageBreakProps,
    PageNumberProps,
    PageProps,
    PageVariantProps,
    RowProps,
    SvgProps,
    TableCellValue,
    TableColumn,
    TableProps,
    TextMarkerAssignment,
    TextProps,
    TextTableColumn,
    TotalPagesProps,
    ViewProps,
} from './components/Types/props.ts'
export type {
    FacturX,
    FacturXLevel,
    Relationship,
    Standard,
} from './ir/ir.generated.ts'
