// The entry that bundlers for web pages resolve through the `browser` export
// condition: the root API, with an openInvoice() that leaves the PDF engine to
// the worker of the page. The one of the root entry would load it on the page,
// like render().
export * from './index.ts'

export { openInvoice } from './invoice/open-invoice-in-page.ts'
