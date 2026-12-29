// Snippet of docs/usage.md: QR codes.
import { createEngine, Document, Page } from '@rentnerkev/pdf'

// #region qr
import { QrCode, Text, View } from '@rentnerkev/pdf'

const guestNetwork = 'WIFI:T:WPA;S:Guests;P:example-password;;'

const codes = (
    <View className="flex items-start gap-4">
        <QrCode
            value="https://example.com/orders/2026-0042"
            alt="Order 2026-0042 on our website"
            className="w-[25mm]"
        />
        <View>
            <QrCode
                value={guestNetwork}
                alt="Access to the guest network"
                errorCorrection="Q"
                className="w-[30mm] text-blue-900"
            />
            <Text className="text-xs">Scan for Wi-Fi</Text>
        </View>
    </View>
)
// #endregion qr

const engine = await createEngine()
const result = await engine.renderDetailed(
    <Document>
        <Page className="p-page">{codes}</Page>
    </Document>,
)

export { result }
