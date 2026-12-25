import { rules } from '../PdfViewer/viewer-styles.ts'

// The styles of the validation section come with its code, as those of the
// tab come with the tab. The section reuses the tab's notes, lists and
// buttons and adds the verdict, the report action and the findings.
export const validationCss = `@layer base{${rules(
    `:where(¶){` +
        `§invoiceValidationStatus¨{margin:0 0 6px;font-weight:600}` +
        `§invoiceValidationStatus¨[data-verdict="invalid"],§invoiceFinding¨[data-severity="error"] §invoiceFindingRule¨{color:#b42318;color:light-dark(#b42318,#fca5a5)}` +
        `§invoiceValidationStatus¨[data-verdict="valid"]{color:#067647;color:light-dark(#067647,#75e0a7)}` +
        `§invoiceValidationDetails¨{margin:0 0 6px;°0;list-style:none}` +
        `§invoiceValidationActions¨{display:flex;margin:0 0 6px}` +
        `§invoiceUnchecked¨{margin:0 0 6px;padding-inline-start:18px;color:¦muted)}` +
        `§invoiceFindingGroup¨{margin:4px 0}` +
        `§invoiceFindingGroup¨>summary{°4px 0;font-weight:600;cursor:pointer}` +
        `§invoiceFindings¨{display:grid;margin:0;°0;list-style:none}` +
        `§invoiceFinding¨{display:grid;gap:2px;°4px 0;µ}` +
        `§invoiceFinding¨>p{margin:0}` +
        `§invoiceFindingRule¨{font-weight:600}` +
        `§invoiceFindingPosition¨{color:¦muted);font-size:12px}` +
        `§invoiceFindingPosition¨ code{font-size:11px}` +
        `§invoiceFinding¨>div{display:flex;flex-wrap:wrap;align-items:center;gap:4px 6px}` +
        `}`,
)}}`
