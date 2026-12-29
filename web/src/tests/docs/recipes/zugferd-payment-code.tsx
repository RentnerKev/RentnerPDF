// Snippet of docs/recipes/zugferd.md: the QR code for the transfer.
// #region payment-code
import {
    InvoicePaymentCode,
    InvoicePaymentTerms,
    Text,
    View,
} from '@rentnerkev/pdf'

/** The end of an invoice: how to pay it, with a code for the banking app. */
export function Payment() {
    return (
        <View className="mt-4 flex items-center gap-4 break-inside-avoid">
            <InvoicePaymentCode className="w-[32mm]" />
            <View className="flex-1">
                <Text className="font-bold">Bezahlen per Banking-App</Text>
                <InvoicePaymentTerms />
            </View>
        </View>
    )
}
// #endregion payment-code
