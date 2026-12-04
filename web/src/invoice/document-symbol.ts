// The evaluator uses the invoice supplied by the caller without importing
// the e-invoice writer into every client bundle that renders JSX.
export const invoiceDocument: unique symbol = /*#__PURE__*/ Symbol.for(
    'rentnerpdf.invoice.document',
)
