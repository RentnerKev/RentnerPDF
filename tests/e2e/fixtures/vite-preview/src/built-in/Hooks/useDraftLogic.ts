import type { ChangeEvent } from 'react'
import { useState } from 'react'
import { invoiceDocument } from '../../pdf/invoice.tsx'

/** A draft that the page shows once the tests ask for it. */
export function useDraftLogic() {
    const [customer, setCustomer] = useState('Example Ltd')
    const [shown, setShown] = useState(false)

    // Two pages.
    const draft = invoiceDocument({
        number: 'RE-2026-0042',
        customer,
        items: 60,
        loadMs: 0,
    })

    function changeCustomer(event: ChangeEvent<HTMLInputElement>): void {
        setCustomer(event.target.value)
    }

    return {
        state: { customer, draft, document: shown ? draft : null },
        handler: { changeCustomer, show: () => setShown(true) },
    }
}
