import { describe, expect, test } from 'bun:test'
import { runOwnChecks } from '../../checks/own.tsx'
import { runParityChecks } from '../../checks/parity.ts'
import { runReactChecks } from '../../checks/react.tsx'
import type { CheckResult } from '../../checks/result.ts'

// `bun test` runs React's development build; `bun run checks` covers the
// production builds, Node.js and React 19.0.0.
async function expectAllPass(results: Promise<CheckResult[]>) {
    for (const result of await results) {
        expect({
            name: result.name,
            ok: result.ok,
            detail: result.detail,
        }).toMatchObject({
            name: result.name,
            ok: true,
        })
    }
}

describe('behavior checks', () => {
    test('React path (react-dom/static)', () => expectAllPass(runReactChecks()))
    test('own JSX runtime', () => expectAllPass(runOwnChecks()))
    test('identical IR across paths', () => expectAllPass(runParityChecks()))
})
