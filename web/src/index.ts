import { nativeBinding } from './native/loader.ts'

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
    Svg,
    Row,
    Table,
    Text,
    TotalPages,
    View,
} from './components/components.ts'
export type {
    AnchorAttributes,
    AnchorProps,
    AttachmentAttributes,
    BookmarkInput,
    BoxAttributes,
    CellAttributes,
    CellProps,
    CellRole,
    DataTableAttributes,
    DataTableProps,
    DocumentAttributes,
    DocumentProps,
    HeadingRole,
    ImageAttributes,
    ImageProps,
    ImageRole,
    KeepAttributes,
    KeepProps,
    LinkAttributes,
    LinkProps,
    MarkerAssignment,
    MarkerProps,
    NavigationAttributes,
    PageAttributes,
    PageBreakProps,
    PageNumberProps,
    PageProps,
    PageRegionProps,
    PageVariantProps,
    SvgAttributes,
    SvgProps,
    RowAttributes,
    RowProps,
    NumberTableColumn,
    TableAttributes,
    TableBaseAttributes,
    TableCellValue,
    TableColumn,
    TableColumnBase,
    TableColumnKey,
    TableColumnLayout,
    TableProps,
    TableRole,
    TextAttributes,
    TextTableColumn,
    TextContent,
    TextMarkerAssignment,
    TextProps,
    TextRole,
    TotalPagesProps,
    ViewAttributes,
    ViewProps,
    ViewRole,
} from './components/Types/props.ts'
export { createEngine } from './engine/create-engine.ts'
export { RentnerPdfError } from './engine/errors.ts'
export { render } from './engine/render.ts'
export type { BackendChoice, BackendName } from './engine/Types/backend.ts'
export type {
    CacheOptions,
    Engine,
    EngineOptions,
    FontSource,
    RenderInput,
} from './engine/Types/engine.ts'
export type { Limits, LimitsInput } from './engine/Types/limits.ts'
export type {
    BatchFailed,
    BatchOptions,
    BatchRendered,
    BatchResult,
    EngineStats,
    RenderOptions,
} from './engine/Types/render-options.ts'
export type {
    RentnerPdfErrorCode,
    RentnerPdfErrorOptions,
} from './engine/Types/errors.ts'
export type {
    PdfBytes,
    RenderResult,
    RenderWarning,
    RentnerPdfWarningCode,
    WrapDiagnostic,
    WrapReason,
} from './engine/Types/render-result.ts'
export {
    anchor,
    cell,
    document,
    image,
    keep,
    link,
    marker,
    page,
    pageBreak,
    pageNumber,
    svg,
    row,
    table,
    text,
    type TextInput,
    totalPages,
    view,
} from './ir/factories.ts'
/** IR types generated from the Rust engine (`ir.Document`, `ir.Node`, …). */
export type * as ir from './ir/ir.generated.ts'
// The IR types that component props use, so props can be typed without
// the `ir` namespace.
export type {
    Dir,
    FacturX,
    FacturXLevel,
    HeaderScope,
    MarkerSelect,
    NumberFormat,
    Orientation,
    PageNumberStyle,
    PageNumbering,
    PageScope,
    PageSize,
    Relationship,
    RunningTotals,
    Standard,
    Style,
    StyleLength,
    TableFooter,
    TextAlign,
} from './ir/ir.generated.ts'
export type {
    AttachmentInput,
    AttachmentSource,
    CellNodeInput,
    DocumentInput,
    ImageNodeInput,
    ImageSource,
    LetterheadInput,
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
} from './ir/Types/input.ts'
export { IR_VERSION } from './ir/version.ts'
export { createContext, useContext } from './jsx/context.ts'
export { Fragment, isElement } from './jsx/element.ts'
export { renderToIr, renderToIrSync } from './jsx/evaluate.ts'
export type { Context, Provider, ProviderProps } from './jsx/Types/context.ts'
export { DEFAULT_THEME_SCOPES, themeFromCss } from './theme/theme-from-css.ts'
export type {
    Theme,
    ThemeFromCssOptions,
    ThemeInput,
    ThemeStylesheet,
    ThemeVariables,
} from './theme/Types/theme.ts'
export type {
    Component,
    Key,
    PdfElement,
    PdfNode,
    SourceLocation,
} from './jsx/Types/element.ts'
export type { WasmModuleSource } from './wasm/loader.ts'

/** Returns the version of the native RentnerPDF engine. */
export function engineVersion(): string {
    return nativeBinding().engineVersion()
}
