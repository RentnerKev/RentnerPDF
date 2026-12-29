// How an invoice is paid: the buyer transfers the amount, or the seller
// collects it with a SEPA direct debit.
import { checkCreditorId, checkIban } from './iban.ts'
import { inputObject, inputText, optionalText } from './input.ts'
import { expected } from './issues.ts'
import type {
    Invoice,
    InvoiceCreditTransferInput,
    InvoiceDirectDebitInput,
    InvoicePaymentInput,
} from './Types/invoice.types.ts'
import type { ReportMistake } from './Types/issue.types.ts'

/** An account or identifier without its spaces, after its check. */
function checkedNumber(
    value: unknown,
    path: string,
    check: typeof checkIban,
    report: ReportMistake,
): string {
    const number = inputText(value, path, report).replace(/\s/gu, '')
    if (number !== '') check(number, path, report)
    return number
}

function creditTransfer(
    payment: InvoiceCreditTransferInput,
    report: ReportMistake,
) {
    return {
        meansCode: payment.meansCode ?? '58',
        iban: checkedNumber(payment.iban, 'payment.iban', checkIban, report),
        accountName: optionalText(
            payment.accountName,
            'payment.accountName',
            report,
        ),
        bic: optionalText(payment.bic, 'payment.bic', report),
        reference: optionalText(payment.reference, 'payment.reference', report),
    }
}

function directDebit(
    payment: InvoiceDirectDebitInput,
    report: ReportMistake,
): InvoiceDirectDebitInput {
    const { debitedIban } = payment
    return {
        meansCode: '59',
        mandateReference: inputText(
            payment.mandateReference,
            'payment.mandateReference',
            report,
        ),
        creditorId: checkedNumber(
            payment.creditorId,
            'payment.creditorId',
            checkCreditorId,
            report,
        ),
        debitedIban:
            debitedIban === undefined
                ? undefined
                : checkedNumber(
                      debitedIban,
                      'payment.debitedIban',
                      checkIban,
                      report,
                  ),
        reference: optionalText(payment.reference, 'payment.reference', report),
    }
}

/** Also without its code, which data that nothing has typed can lack. */
function isDirectDebit(
    payment: InvoicePaymentInput | null,
): payment is InvoiceDirectDebitInput {
    return (
        payment?.meansCode === '59' ||
        (payment?.meansCode === undefined &&
            payment?.mandateReference !== undefined)
    )
}

export function invoicePayment(
    value: InvoicePaymentInput | undefined,
    report: ReportMistake,
): Invoice['payment'] {
    if (value === undefined) return undefined
    if (isDirectDebit(value)) {
        const payment = inputObject(value, 'directDebit', 'payment', report)
        if (payment === undefined) return undefined
        if (payment.meansCode !== '59') {
            report(
                'payment.meansCode',
                expected('"59" for a SEPA direct debit', payment.meansCode),
            )
        }
        return Object.freeze(directDebit(payment, report))
    }
    const payment = inputObject(value, 'creditTransfer', 'payment', report)
    if (payment === undefined) return undefined
    const { meansCode } = payment
    if (meansCode !== undefined && meansCode !== '30' && meansCode !== '58') {
        report(
            'payment.meansCode',
            expected(
                '"58" or "30" for a credit transfer or "59" for a SEPA direct debit',
                meansCode,
            ),
        )
    }
    return Object.freeze(creditTransfer(payment, report))
}
