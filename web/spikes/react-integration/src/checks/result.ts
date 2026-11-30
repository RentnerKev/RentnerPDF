/** Outcome of one behavior check. `info` checks record behavior without failing. */
export interface CheckResult {
    readonly group: 'react' | 'own' | 'walker' | 'parity'
    readonly name: string
    readonly ok: boolean
    readonly info?: boolean
    readonly detail: string
}

export type Check = () => Promise<Omit<CheckResult, 'group' | 'name'>>

export async function runChecks(
    group: CheckResult['group'],
    checks: Record<string, Check>,
): Promise<CheckResult[]> {
    const results: CheckResult[] = []
    for (const [name, check] of Object.entries(checks)) {
        // Sequential on purpose: checks patch console.error and share counters.
        try {
            // oxlint-disable-next-line no-await-in-loop
            results.push({ group, name, ...(await check()) })
        } catch (error) {
            results.push({
                group,
                name,
                ok: false,
                detail: `threw: ${error instanceof Error ? error.message : String(error)}`,
            })
        }
    }
    return results
}

export function delay<T>(ms: number, value: T): Promise<T> {
    return new Promise((resolve) => setTimeout(() => resolve(value), ms))
}

/** Collects all `t: 'text'` strings of a canonical IR tree. */
export function texts(node: unknown, out: string[] = []): string[] {
    if (typeof node === 'string') out.push(node)
    else if (Array.isArray(node)) for (const child of node) texts(child, out)
    else if (typeof node === 'object' && node !== null) {
        for (const [key, value] of Object.entries(node)) {
            if (
                key === 'c' ||
                key === 'pages' ||
                key === 'header' ||
                key === 'footer'
            ) {
                texts(value, out)
            }
        }
    }
    return out
}

/** Collects every value of `key` in a canonical IR tree. */
export function collectKey(
    node: unknown,
    key: string,
    out: unknown[] = [],
): unknown[] {
    if (Array.isArray(node))
        for (const child of node) collectKey(child, key, out)
    else if (typeof node === 'object' && node !== null) {
        for (const [name, value] of Object.entries(node)) {
            if (name === key) out.push(value)
            collectKey(value, key, out)
        }
    }
    return out
}
