import { rules } from '../PdfViewer/viewer-styles.ts'

/** What the sidebar has while it shows the tab. */
const invoiceTab = '>[data-pdf-part~="invoicePanel"]'

// The styles of the invoice tab come with its code, so that viewers without
// the tab do not load them. As the viewer's own, they sit in the base layer
// and apply to styled viewers only. The sidebar widens while it shows the tab
// and covers the pages of a viewer without room for both; an XML source shows
// the invoice in a column in place of the pages.
export const invoiceCss = `@layer base{${rules(
    `:where(¶){` +
        `§body¨:has(>aside${invoiceTab}){position:relative;container:pdf-invoice/inline-size}` +
        `§sidebar¨:has(${invoiceTab}){width:min(60%,440px)}` +
        `§invoiceSource¨{¬¦surface)}` +
        `§invoiceSource¨ [data-pdf-part~="invoiceData"]{±;width:min(100%,760px);margin-inline:auto;font-size:14px}` +
        `§invoiceSource¨ [data-pdf-part~="invoiceFooter"]{display:flex;justify-content:center}` +
        `§invoiceData¨{display:grid;grid-template-columns:minmax(0,1fr);°6px 10px 12px;font-size:13px;line-height:1.35;overflow-wrap:anywhere}` +
        `§originalValuesButton¨{justify-self:start}` +
        `§originalValuesButton¨[aria-pressed="true"]{¬¦selected);color:¦accent)}` +
        `§invoiceHeading¨{margin:12px 0 4px;font-size:14px;font-weight:600}` +
        `& h4[data-pdf-part~="invoiceHeading"]{margin:8px 0 2px;font-size:13px}` +
        `§invoiceFields¨{margin:0}` +
        `§invoiceFields¨>div{display:grid;grid-template-columns:minmax(0,2fr) minmax(0,3fr);gap:0 8px;°2px 0}` +
        `§invoiceFields¨ dt{color:¦muted)}` +
        `§invoiceFields¨ dd{grid-column:2;margin:0;white-space:pre-line}` +
        `§downloadInvoiceAttachmentButton¨{padding-block:4px;line-height:1.35;text-align:start}` +
        `§invoiceTable¨{width:100%;border-collapse:collapse;¥}` +
        `§invoiceTable¨ :is(th,td){°3px 4px;text-align:start;vertical-align:top;µ}` +
        `§invoiceTable¨ th{color:¦muted);font-weight:500}` +
        `§invoiceTable¨ [data-pdf-part~="invoiceAmount"]{text-align:end;white-space:nowrap}` +
        `§invoiceTotals¨ tr:last-child>*{color:inherit;font-weight:600}` +
        `§invoiceLineButton¨{border:0;°0;¬transparent;color:¦accent);font:inherit;text-align:start;cursor:pointer}` +
        `§invoiceLineDetails¨{°2px 4px 8px 14px}` +
        `§invoiceNote¨,§invoiceComparisonSummary¨{margin:0 0 6px;color:¦muted)}` +
        `§invoiceComparison¨{display:grid;margin:0;°0;list-style:none}` +
        `§invoiceComparedField¨{display:grid;grid-template-columns:minmax(0,2fr) minmax(0,3fr);gap:2px 8px;°4px 0;µ}` +
        `§invoiceComparedField¨>:nth-child(odd){color:¦muted)}` +
        `§invoiceComparedField¨>:last-child{display:flex;flex-wrap:wrap;align-items:center;gap:4px 6px}` +
        `§invoiceComparisonStatus¨{font-weight:600}` +
        `& [data-status="different"]>[data-pdf-part~="invoiceComparisonStatus"]{color:#b42318;color:light-dark(#b42318,#fca5a5)}` +
        `& [data-status="match"]>[data-pdf-part~="invoiceComparisonStatus"]{color:inherit;font-weight:500}` +
        `§invoiceJumpButton¨{min-height:24px;°0 6px;font-size:12px}` +
        `@container pdf-invoice (max-width:560px){` +
        `§sidebar¨:has(${invoiceTab}){position:absolute;inset:0;width:auto;border:0}` +
        // Hidden pages keep their size and place, but take no focus.
        `§sidebar¨:not([hidden])~[data-pdf-part~="viewport"]{visibility:hidden}` +
        // Whole words: a table that has no room for them scrolls.
        `§invoiceTable¨{overflow-wrap:break-word}}` +
        `}`,
)}}`
