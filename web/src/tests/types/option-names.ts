// `optionNames` lists exactly the options of every function: a new option
// that is missing there would give a warning.
import type { optionNames } from '../../engine/option-names.ts'
import type { OptionTaker } from '../../engine/Types/option-names.types.ts'
import type { PdfSettings } from '../../engine/Types/pdf-config.types.ts'
import type {
    BatchOptions,
    EngineOptions,
    ExportPagesOptions,
    GetInvoiceFileOptions,
    MergePdfsOptions,
    PdfRequestOptions,
    PdfResponseOptions,
    PreviewOptions,
    PreviewResponseOptions,
    ReceivedInvoicePdfOptions,
    RenderOptions,
    WorkerEngineOptions,
    XmlInvoiceRenderOptions,
} from '../../index.ts'
import type { RenderToPdfOptions, RenderToPreviewOptions } from '../../react.ts'

type Words<Text extends string> = Text extends `${infer Word} ${infer Rest}`
    ? Word | Words<Rest>
    : Exclude<Text, ''>
type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false

interface Options {
    'configurePdf()': PdfSettings
    '`browser`': NonNullable<PdfSettings['browser']>
    'createEngine()': EngineOptions
    'createWorkerEngine()': WorkerEngineOptions
    '`cache`': NonNullable<EngineOptions['cache']>
    'a render': RenderOptions
    'renderPreview()': PreviewOptions
    'renderMany()': BatchOptions
    'exportPages()': ExportPagesOptions
    'mergePdfs()': MergePdfsOptions
    'getInvoiceFile()': GetInvoiceFileOptions
    'renderToPdf()': RenderToPdfOptions
    'renderToPreview()': RenderToPreviewOptions
    'pdfResponse()': PdfRequestOptions
    'pdfResponse(pdf)': PdfResponseOptions
    'previewResponse()': PreviewResponseOptions
    'renderXmlInvoice()': XmlInvoiceRenderOptions
    'toPdf()': ReceivedInvoicePdfOptions
}

// An error here names the function whose list differs from its options.
export const complete: {
    readonly [Taker in OptionTaker]: Same<
        Words<(typeof optionNames)[Taker]>,
        keyof Options[Taker]
    >
} = {
    'configurePdf()': true,
    '`browser`': true,
    'createEngine()': true,
    'createWorkerEngine()': true,
    '`cache`': true,
    'a render': true,
    'renderPreview()': true,
    'renderMany()': true,
    'exportPages()': true,
    'mergePdfs()': true,
    'getInvoiceFile()': true,
    'renderToPdf()': true,
    'renderToPreview()': true,
    'pdfResponse()': true,
    'pdfResponse(pdf)': true,
    'previewResponse()': true,
    'renderXmlInvoice()': true,
    'toPdf()': true,
}
