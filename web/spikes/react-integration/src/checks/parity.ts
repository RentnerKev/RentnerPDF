import { createElement, useContext, createContext } from 'react'
import { loadAddon } from '../native/addon.ts'
import { jsx } from '../own/jsx-runtime.ts'
import type { Component } from '../own/element.ts'
import { canonicalIr, type PathName } from '../paths.ts'
import { resolveStreamMode } from '../react/render.ts'
import { invoiceData, ledgerRows } from '../scenarios/data.ts'
import * as OwnDocuments from '../scenarios/own/documents.tsx'
import * as ReactDocuments from '../scenarios/react/documents.tsx'
import { walkToIr } from '../walker/walk.ts'
import { type Check, runChecks } from './result.ts'

const invoice = invoiceData()
const rows = ledgerRows(200)

const scenarios = {
    'S2 invoice': {
        own: () => jsx(OwnDocuments.Invoice as Component, { data: invoice }),
        react: () => createElement(ReactDocuments.Invoice, { data: invoice }),
    },
    'S4 element table (200 rows)': {
        own: () => jsx(OwnDocuments.LedgerElements as Component, { rows }),
        react: () => createElement(ReactDocuments.LedgerElements, { rows }),
    },
    'S4 data table (200 rows)': {
        own: () => jsx(OwnDocuments.LedgerData as Component, { rows }),
        react: () => createElement(ReactDocuments.LedgerData, { rows }),
    },
}

function reactPaths(): PathName[] {
    const paths: PathName[] = ['walker', 'react-node']
    if (resolveStreamMode() === 'web') paths.push('react-web')
    return paths
}

const checks: Record<string, Check> = {}
for (const [name, scenario] of Object.entries(scenarios)) {
    checks[`${name}: identical IR across paths`] = async () => {
        const addon = loadAddon()
        const reference = await canonicalIr('own', scenario.own, addon)
        const paths = reactPaths()
        const irs = await Promise.all(
            paths.map((path) => canonicalIr(path, scenario.react, addon)),
        )
        const mismatches = paths.filter((_, index) => irs[index] !== reference)
        return {
            ok: mismatches.length === 0,
            detail: `${reference.length} B canonical IR; compared own with ${reactPaths().join(', ')}${mismatches.length ? `; mismatches: ${mismatches.join(', ')}` : ''}`,
        }
    }
}

const Theme = createContext('x')
function UsesHook() {
    return createElement('rpdf-text', null, useContext(Theme))
}

checks['walker: hooks fail outside React'] = async () => {
    try {
        walkToIr(createElement(UsesHook))
        return { ok: false, detail: 'hook call did not throw' }
    } catch (error) {
        const message = error instanceof Error ? error.message : String(error)
        return {
            ok: /hook|null|dispatcher|useContext/i.test(message),
            detail: message.split('\n')[0] ?? '',
        }
    }
}

export function runParityChecks() {
    return runChecks('parity', checks)
}
