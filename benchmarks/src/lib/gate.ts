import { type SpawnSyncReturns, spawnSync } from 'node:child_process'
import { extractText, getDocumentProxy, getResolvedPDFJS } from 'unpdf'
import type { LibraryId } from '../adapters/Types/adapter.types.ts'
import type { GateCheck, GateResult } from '../measure/Types/result.types.ts'
import type { Scenario } from '../scenarios/Types/scenario.types.ts'

const standard14 =
    /\/BaseFont\s*\/(?:[A-Z]{6}\+)?(?:Helvetica|Times|Courier|Symbol|ZapfDingbats)\b/g

interface FontInfo {
    readonly embeddedFontFiles: number
    readonly standard14: readonly string[]
}

/**
 * Scans the uncompressed PDF objects for font programs. Font dictionaries are
 * not inside object streams in the outputs measured here; a library that
 * compresses them needs a real PDF parser instead.
 */
export function fontInfo(bytes: Uint8Array): FontInfo {
    const text = new TextDecoder('latin1').decode(bytes)
    return {
        embeddedFontFiles: text.match(/\/FontFile[23]?\b/g)?.length ?? 0,
        standard14: [...new Set(text.match(standard14) ?? [])],
    }
}

// Text extraction can interleave control codes for shaped glyphs and
// discretionary hyphens at line breaks. Neither is part of the wording.
const ignored = /[\s\p{Cc}\u00ad]+/gu

function compact(value: string): string {
    return value.replace(ignored, '')
}

/** Extracted text without whitespace, and where whitespace separated it. */
interface Haystack {
    readonly text: string
    /** 1 where ignored characters stood before `text[index]`. */
    readonly separated: Uint8Array
}

function haystackOf(value: string): Haystack {
    const parts: string[] = []
    const breaks: number[] = []
    let length = 0
    let last = 0
    for (const match of value.matchAll(ignored)) {
        const part = value.slice(last, match.index)
        parts.push(part)
        length += part.length
        breaks.push(length)
        last = match.index + match[0].length
    }
    const tail = value.slice(last)
    parts.push(tail)
    const separated = new Uint8Array(length + tail.length + 1)
    for (const index of breaks) separated[index] = 1
    return { text: parts.join(''), separated }
}

const digit = /\p{Nd}/u

/**
 * Whether a number at an end of `needle` ends at `index` of the haystack
 * too: "1 Finance report, part 1" must not match inside "11 Finance report,
 * part 11". Only digits need the boundary; a string may start or end inside
 * a word.
 */
function boundary(
    { separated }: Haystack,
    index: number,
    edge: string | undefined,
    neighbour: string | undefined,
): boolean {
    return (
        separated[index] === 1 ||
        !digit.test(edge ?? '') ||
        !digit.test(neighbour ?? '')
    )
}

/** The first match of `needle` from `from` on, ignoring whitespace. */
function find(haystack: Haystack, needle: string, from = 0): number {
    const { text } = haystack
    for (
        let index = text.indexOf(needle, from);
        index >= 0;
        index = text.indexOf(needle, index + 1)
    ) {
        const end = index + needle.length
        if (
            boundary(haystack, index, needle[0], text[index - 1]) &&
            boundary(haystack, end, needle.at(-1), text[end])
        )
            return index
    }
    return -1
}

/**
 * Strings from `expected` that the extracted text does not contain, ignoring
 * whitespace; a number at either end must not continue a longer number.
 */
export function missingStrings(
    text: string,
    expected: readonly string[],
): string[] {
    const haystack = haystackOf(text)
    return expected.filter((value) => find(haystack, compact(value)) < 0)
}

/**
 * `missingStrings` for strings in document order: each search starts where
 * the last match ended, so the check stays linear in the text (S11). A
 * string that is not found leaves the cursor where it was.
 */
export function missingStringsInOrder(
    text: string,
    expected: readonly string[],
): string[] {
    const haystack = haystackOf(text)
    const missing: string[] = []
    let cursor = 0
    for (const value of expected) {
        const needle = compact(value)
        const index = find(haystack, needle, cursor)
        if (index < 0) missing.push(value)
        else cursor = index + needle.length
    }
    return missing
}

function isReportPageLabel(value: string): boolean {
    return /^Page \d+ of \d+$/.test(value)
}

/** A paragraph can cross a page even when its footer is extracted between the parts. */
export function checkReportText(
    text: string,
    expected: readonly string[],
    allText: readonly string[],
    inOrder = false,
) {
    const body = text.replaceAll(/^Page \d+ of \d+$/gm, '')
    function compare(strings: readonly string[], ordered = false): string[] {
        const paragraphs = strings.filter((value) => !isReportPageLabel(value))
        const labels = strings.filter(isReportPageLabel)
        const findMissing = ordered ? missingStringsInOrder : missingStrings
        return [
            ...findMissing(body, paragraphs),
            ...(labels.length === 0 ? [] : missingStrings(text, labels)),
        ]
    }
    return { missing: compare(expected), lost: compare(allText, inOrder) }
}

function check(
    name: string,
    passed: boolean,
    detail: string,
    required = true,
): GateCheck {
    return {
        name,
        status: passed ? 'passed' : 'failed',
        required,
        detail,
    }
}

/**
 * Image XObjects in the uncompressed PDF objects, soft masks included (a
 * PNG with alpha adds one), so at least one per drawn image.
 */
function imageCount(bytes: Uint8Array): number {
    return (
        new TextDecoder('latin1').decode(bytes).match(/\/Subtype\s*\/Image\b/g)
            ?.length ?? 0
    )
}

function imageCheck(bytes: Uint8Array, minimum: number): GateCheck {
    const count = imageCount(bytes)
    return check(
        'images',
        count >= minimum,
        `${count} image XObjects, at least ${minimum} expected`,
    )
}

async function vectorCheck(
    pdf: Awaited<ReturnType<typeof getDocumentProxy>>,
    minimum: number,
): Promise<GateCheck> {
    const { OPS } = await getResolvedPDFJS()
    const paths = await Promise.all(
        Array.from({ length: pdf.numPages }, async (_, index) => {
            const page = await pdf.getPage(index + 1)
            const { fnArray, argsArray } = await page.getOperatorList()
            return fnArray.filter((op: number, entry: number) => {
                const args: unknown = argsArray[entry]
                return (
                    op === OPS.stroke ||
                    (op === OPS.constructPath &&
                        Array.isArray(args) &&
                        args[0] === OPS.stroke)
                )
            }).length
        }),
    )
    const count = paths.reduce((total, page) => total + page, 0)
    return check(
        'vector paths',
        count >= minimum,
        `${count} stroked paths, at least ${minimum} expected`,
    )
}

export function gateResult(checks: readonly GateCheck[]): GateResult {
    return {
        passed: checks.every(
            (entry) => !entry.required || entry.status !== 'failed',
        ),
        checks,
    }
}

/**
 * One gate for several PDFs of a load scenario: every check is prefixed
 * with its PDF's label, and the gate passes when every PDF passes.
 */
export function combineGates(
    gates: readonly { readonly label: string; readonly gate: GateResult }[],
): GateResult {
    return gateResult(
        gates.flatMap(({ label, gate }) =>
            gate.checks.map((entry) => ({
                ...entry,
                name: `${label}: ${entry.name}`,
            })),
        ),
    )
}

/**
 * The check for one `qpdf --check` run: skipped when qpdf is not on the
 * PATH; exit code 3 means warnings only. qpdf writes its errors to stderr
 * and its status lines to stdout; the detail keeps both on one line.
 */
export function qpdfResult(result: SpawnSyncReturns<string>): GateCheck {
    if (result.error) {
        if ((result.error as NodeJS.ErrnoException).code === 'ENOENT') {
            return {
                name: 'qpdf',
                status: 'skipped',
                required: true,
                detail: 'qpdf not found on PATH',
            }
        }
        return check('qpdf', false, `qpdf did not run: ${result.error.message}`)
    }
    const ok = result.status === 0 || result.status === 3
    const output = `${result.stderr ?? ''}\n${result.stdout ?? ''}`
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line !== '')
        .join(' · ')
    return check(
        'qpdf',
        ok,
        ok || output === ''
            ? `exit ${result.status}`
            : `exit ${result.status}: ${output}`,
    )
}

/** `qpdf --check` when qpdf is on the PATH. */
function qpdfCheck(path: string): GateCheck {
    return qpdfResult(
        spawnSync('qpdf', ['--check', path], {
            encoding: 'utf8',
            // A broken large document can print many warnings.
            maxBuffer: 64 * 1024 * 1024,
        }),
    )
}

function headerCheck(bytes: Uint8Array): GateCheck {
    return check(
        'header',
        new TextDecoder('latin1').decode(bytes.subarray(0, 5)) === '%PDF-',
        'file starts with %PDF-',
    )
}

async function readGate(
    bytes: Uint8Array,
    path: string,
    scenario: Scenario,
    library?: LibraryId,
): Promise<GateResult> {
    const typstArabic =
        library === 'typst' && scenario.kind === 'typography'
            ? scenario.arabic
            : undefined
    // pdf.js may detach the buffer it receives, so it gets a real copy
    // (`Buffer#slice` would share memory with the caller's bytes).
    const pdf = await getDocumentProxy(
        new Uint8Array(bytes),
        typstArabic === undefined ? undefined : { fontExtraProperties: true },
    )
    const vectors =
        scenario.minPaths === undefined
            ? []
            : [await vectorCheck(pdf, scenario.minPaths)]
    const { totalPages, text } = await extractText(pdf, { mergePages: true })
    const findings =
        scenario.kind === 'report'
            ? checkReportText(
                  text,
                  scenario.expectedText,
                  scenario.allText,
                  scenario.textInOrder,
              )
            : {
                  missing: missingStrings(text, scenario.expectedText),
                  lost: scenario.textInOrder
                      ? missingStringsInOrder(text, scenario.allText)
                      : missingStrings(text, scenario.allText),
              }
    const arabicRecovered =
        typstArabic !== undefined &&
        findings.missing.includes(typstArabic) &&
        (await (
            await import('./typst-arabic.ts')
        ).readTypstArabic(await pdf.getPage(1))) === typstArabic
    const { missing, lost } = arabicRecovered
        ? {
              missing: findings.missing.filter(
                  (value) => value !== typstArabic,
              ),
              lost: findings.lost.filter((value) => value !== typstArabic),
          }
        : findings
    const fonts = fontInfo(bytes)
    const eInvoice =
        scenario.kind === 'invoice' && scenario.eInvoice === true
            ? await (
                  await import('./e-invoice-gate.ts')
              ).eInvoiceChecks(pdf, scenario)
            : []
    return gateResult([
        headerCheck(bytes),
        check(
            'pages',
            totalPages === scenario.pages,
            `${totalPages} of ${scenario.pages} expected`,
        ),
        check(
            'text',
            missing.length === 0,
            missing.length === 0
                ? `${scenario.expectedText.length} key strings found${arabicRecovered ? ' (Arabic verified from painted glyphs)' : ''}`
                : `missing: ${missing.join(' | ')}`,
        ),
        check(
            'fonts',
            fonts.embeddedFontFiles > 0 && fonts.standard14.length === 0,
            `${fonts.embeddedFontFiles} embedded font program(s)${fonts.standard14.length > 0 ? `, standard 14: ${fonts.standard14.join(', ')}` : ''}`,
        ),
        ...(scenario.minImages === undefined
            ? []
            : [imageCheck(bytes, scenario.minImages)]),
        ...vectors,
        check(
            'text-fidelity',
            lost.length === 0,
            lost.length === 0
                ? `all ${scenario.allText.length} strings extractable`
                : `${lost.length} of ${scenario.allText.length} strings not extractable, e.g. ${lost.slice(0, 3).join(' | ')}`,
            false,
        ),
        ...eInvoice,
        qpdfCheck(path),
    ])
}

export async function runGate(
    bytes: Uint8Array,
    path: string,
    scenario: Scenario,
    library?: LibraryId,
): Promise<GateResult> {
    try {
        return await readGate(bytes, path, scenario, library)
    } catch (error) {
        // A library can write a file that pdf.js cannot read (empty, no
        // valid structure) and still exit with code 0. That fails its gate;
        // it must not end the run for every library measured after it.
        return gateResult([
            headerCheck(bytes),
            check(
                'parse',
                false,
                `pdf.js cannot read the file: ${error instanceof Error ? error.message : String(error)}`,
            ),
            qpdfCheck(path),
        ])
    }
}
