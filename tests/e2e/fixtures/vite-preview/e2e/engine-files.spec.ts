import { expect, test } from '@playwright/test'
import { base, basePort, devPort, origin } from './servers.ts'
import { openChecks, runCheck } from './worker-helpers.ts'

// `rentnerPdf()` serves the files that the engine loads at run time with
// every `base`, in a build and in `vite dev`. The other tests load them from
// the build at the root.

for (const { name, port } of [
    { name: 'a build', port: basePort },
    { name: 'vite dev', port: devPort },
])
    test(`${name} with another base serves the engine files`, async ({
        page,
    }) => {
        await openChecks(page, `${origin(port)}${base}checks.html`)
        expect(await runCheck(page, 'engineFiles')).toEqual({
            backend: 'wasm',
            header: '%PDF-',
            invoice: 'ready',
        })
        const invoice = {
            number: 'CN-2026-0007',
            type: 'credit-note',
            valid: false,
            unvalidated: true,
            view: '%PDF-',
        }
        expect(await runCheck(page, 'receivedInvoice')).toEqual({
            xml: { ...invoice, fileName: 'invoice.xml' },
            pdf: { ...invoice, fileName: 'factur-x.xml' },
            encrypted: 'ENCRYPTED',
            other: 'NO_INVOICE',
        })
    })
