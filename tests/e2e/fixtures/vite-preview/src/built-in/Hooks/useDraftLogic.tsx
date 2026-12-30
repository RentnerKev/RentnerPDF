import type { ChangeEvent } from 'react'
import { useState } from 'react'
import { invoiceDocument } from '../../pdf/invoice.tsx'
import { BrokenReactInvoice, ReactInvoice } from '../../pdf/react-invoice.tsx'

const query = new URLSearchParams(location.search)

/**
 * A draft that the page shows once the tests ask for it. With `?react`, its
 * document consists of React components.
 */
export function useDraftLogic() {
    const [customer, setCustomer] = useState('Example Ltd')
    const [shown, setShown] = useState(false)
    const [broken, setBroken] = useState(false)

    // Two pages.
    const values = {
        number: 'RE-2026-0042',
        customer,
        items: 60,
        loadMs: 0,
    }
    const invoice = query.has('react') ? (
        <ReactInvoice {...values} />
    ) : (
        invoiceDocument(values)
    )
    const draft = broken ? <BrokenReactInvoice /> : invoice

    function changeCustomer(event: ChangeEvent<HTMLInputElement>): void {
        setCustomer(event.target.value)
    }

    return {
        state: { customer, draft, document: shown ? draft : null, broken },
        handler: {
            changeCustomer,
            show: () => setShown(true),
            toggleBroken: () => setBroken((current) => !current),
        },
    }
}
