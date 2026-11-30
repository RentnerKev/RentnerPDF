import { version } from 'react'
import { runOwnChecks } from './own.tsx'
import { runParityChecks } from './parity.ts'
import { runReactChecks } from './react.tsx'

/** Runs every behavior check and prints one JSON line (consumed by scripts/checks.ts). */
const results = [
    ...(await runReactChecks()),
    ...(await runOwnChecks()),
    ...(await runParityChecks()),
]
const runtime =
    typeof Bun === 'undefined'
        ? `node ${process.version}`
        : `bun ${Bun.version}`
console.log(
    JSON.stringify({
        runtime,
        react: version,
        nodeEnv: process.env.NODE_ENV ?? null,
        results,
    }),
)
process.exitCode = results.every((result) => result.ok) ? 0 : 1
