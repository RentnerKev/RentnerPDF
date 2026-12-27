// Checks a route that answers with `previewResponse()` on the server of a
// framework: the pages, refused bodies, a failed document and browsers that
// leave. The routes of the fixtures list their answers for a GET request.
import { connect } from 'node:net'
import { delay } from '../../../scripts/lib/process.ts'

const draft = { number: 'RE-2026-0042', waitMs: 0 }

function post(
    url: string,
    body: string,
    signal = AbortSignal.timeout(120_000),
): Promise<Response> {
    return fetch(url, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body,
        signal,
    })
}

function preview(input: unknown): string {
    return JSON.stringify({ input, request: '' })
}

async function readAnswers(url: string): Promise<(number | string)[]> {
    const response = await fetch(url, { signal: AbortSignal.timeout(120_000) })
    return (await response.json()) as (number | string)[]
}

/**
 * The answers after the first `count` ones, once there are `expected` ones and
 * none is open.
 */
async function answersAfter(
    url: string,
    count: number,
    expected = 0,
): Promise<(number | string)[]> {
    let answers: (number | string)[] = []
    for (let attempt = 0; attempt < 50; attempt++) {
        // eslint-disable-next-line no-await-in-loop -- polls one server until it has answered
        answers = (await readAnswers(url)).slice(count)
        if (answers.length >= expected && !answers.includes('open')) break
        // eslint-disable-next-line no-await-in-loop -- polls one server until it has answered
        await delay(100)
    }
    return answers
}

/** Closes the connection in the middle of the body. */
function postHalf(url: string): Promise<void> {
    const { hostname, port, pathname } = new URL(url)
    const body = preview(draft)
    return new Promise((resolve, reject) => {
        const socket = connect(Number(port), hostname, () => {
            socket.write(
                `POST ${pathname} HTTP/1.1\r\nhost: ${hostname}\r\ncontent-type: application/json\r\ncontent-length: ${body.length}\r\n\r\n${body.slice(0, 20)}`,
            )
            setTimeout(() => socket.destroy(), 200)
        })
        socket.once('error', reject)
        socket.once('close', () => resolve())
    })
}

/** Runs the checks; `output` is what the server has written so far. */
export async function checkPreviewRoute(
    url: string,
    label: string,
    output: () => string,
): Promise<void> {
    const problems: string[] = []
    function check(name: string, actual: unknown, expected: unknown): void {
        if (actual !== expected)
            problems.push(`${name}: ${String(actual)}, not ${String(expected)}`)
    }

    const pages = await post(url, preview(draft))
    check('status', pages.status, 200)
    check('cache-control', pages.headers.get('cache-control'), 'no-store')
    check('start of the pages', (await pages.text()).slice(0, 4), 'RPDL')
    for (const [name, body, status] of [
        ['broken JSON', '{', 400],
        ['another body', JSON.stringify({ draft }), 400],
        ['a body above the limit', preview('x'.repeat(5 * 1024 * 1024)), 413],
        ['an answer of the application', preview({}), 422],
        ['a failed document', preview({ ...draft, number: 'RE-0' }), 500],
    ] as const) {
        // eslint-disable-next-line no-await-in-loop -- one request at a time keeps the order of the answers
        const response = await post(url, body)
        check(name, response.status, status)
        // eslint-disable-next-line no-await-in-loop -- frees the connection
        await response.arrayBuffer()
    }

    // The failed document is in the log; browsers that leave add nothing.
    const { length } = output()
    const cancelled = await readAnswers(url)
    await post(
        url,
        preview({ ...draft, waitMs: 1_000 }),
        AbortSignal.timeout(300),
    ).then(
        () => problems.push('the cancelled request has an answer'),
        () => undefined,
    )
    const [answer] = await answersAfter(url, cancelled.length, 1)
    check('a cancelled request', answer, 499)
    // Not every server calls the route before it has the whole body.
    await postHalf(url)
    await delay(500)
    for (const other of await answersAfter(url, cancelled.length + 1))
        check('a request with half a body', other, 499)
    // TanStack Start itself logs an `AbortError` for every cancelled request.
    const [error] = /RentnerPdfError|ABORTED/.exec(output().slice(length)) ?? []
    check('the log for browsers that left', error, undefined)

    if (problems.length > 0)
        throw new Error(`${label}:\n${problems.join('\n')}`)
    console.log(`ok: ${label}`)
}
