/** @jsxImportSource @rentnerkev/pdf */
import { Document, Page, Text, View } from '@rentnerkev/pdf'

export function Invoice({ total }: { total: string }) {
    return (
        <Document title="Invoice">
            <Page size="A4" className="p-page text-ink">
                <View className="flex justify-between keep-with-next">
                    <Text className="text-2xl font-bold text-brand">
                        Invoice
                    </Text>
                </View>
                <Text className="mt-[1cm] text-right text-sm widows-2">
                    Total: {total}
                </Text>
            </Page>
        </Document>
    )
}
