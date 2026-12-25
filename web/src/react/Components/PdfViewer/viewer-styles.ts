import type {
    PdfViewerClassNames,
    PdfViewerPart,
    PdfViewerProps,
} from './Types/viewer.types.ts'
import { viewerText } from './viewer-text.ts'

export interface ViewerPartProps {
    readonly 'data-pdf-part': string
    readonly className: string | undefined
}

/** Keep slot attributes stable for plain CSS as well as utility classes. */
export function viewerParts(
    classNames?: PdfViewerClassNames,
    className?: string,
    tooltip?: PdfViewerProps['tooltip'],
    language?: PdfViewerProps['language'],
) {
    const cache = new Map<string, ViewerPartProps>()
    function part(...keys: PdfViewerPart[]): ViewerPartProps {
        const name = keys.length === 1 ? keys[0]! : keys.join(' ')
        const cached = cache.get(name)
        if (cached !== undefined) return cached
        let combined = keys[0] === 'root' && className ? className : ''
        if (classNames) {
            for (const key of keys) {
                const value = classNames[key]
                if (value) combined = combined ? `${combined} ${value}` : value
            }
        }
        const result: ViewerPartProps = {
            'data-pdf-part': name,
            className: combined || undefined,
        }
        cache.set(name, result)
        return result
    }
    // The toolbar and page links share this per-viewer presentation hook.
    part.tooltip = tooltip
    // Every component has its part, and so the texts of the viewer.
    part.text = viewerText(language)
    // The `lang` of what stays English in a viewer of a certain language.
    part.english = part.text.lang && 'en'
    return part
}

export type ViewerPart = ReturnType<typeof viewerParts>

const paletteTokens = [
    'bg',
    'surface',
    'controls',
    'text',
    'muted',
    'border',
    'hover',
    'selected',
    'accent',
    'shadow',
] as const

function palette(scheme: string, values: readonly string[]) {
    return `color-scheme:${scheme};${paletteTokens.map((token, i) => `--pdf-viewer-${token}:${values[i]}`).join(';')};`
}

const lightPalette = palette('light', [
    '#e8edf4',
    '#f8fafc',
    '#fff',
    '#1e293b',
    '#475569',
    '#cbd5e1',
    '#e2e8f0',
    '#dbeafe',
    '#1d4ed8',
    '#17203330',
])

const darkPalette = palette('dark', [
    '#111827',
    '#182235',
    '#233048',
    '#e2e8f0',
    '#b6c4d7',
    '#43526a',
    '#334460',
    '#203b61',
    '#93c5fd',
    '#0008',
])

const tokens: readonly (readonly [string, string])[] = [
    ['¶', '[data-rentnerpdf-viewer="styled"]'],
    ['µ', 'border-bottom:1px solid ¦border)'],
    ['¤', 'border:1px solid ¦border)'],
    ['¥', 'font-variant-numeric:tabular-nums'],
    ['±', 'box-sizing:border-box'],
    ['¬', 'background:'],
    ['°', 'padding:'],
    ['§', '& [data-pdf-part~="'],
    ['¨', '"]'],
    ['¦', 'var(--pdf-viewer-'],
]

/** Expands the shorthand tokens of the viewer's stylesheets. */
export function rules(body: string) {
    let css = body
    for (const [key, value] of tokens) css = css.replaceAll(key, value)
    return css
}

// Tailwind's utilities layer and ordinary unlayered CSS override the defaults.
// Scope every rule to a styled viewer, including when both modes share a page.
export const viewerCss = `@layer base{${rules(
    `¶{${lightPalette}height:min(70vh,640px);min-height:160px;overflow:hidden;¤;border-radius:8px;¬¦bg);color:¦text);font:14px system-ui,sans-serif;±}` +
        `¶[data-pdf-theme="dark"]{${darkPalette}}` +
        `@media(prefers-color-scheme:dark){¶[data-pdf-theme="auto"]{${darkPalette}}}` +
        `:where(¶){` +
        `§toolbar¨,§searchBar¨{display:flex;flex-wrap:wrap;align-items:center;flex-shrink:0;gap:6px 16px;°7px 10px;¬¦surface);µ}` +
        `§toolbar¨{justify-content:center}` +
        `§searchBar¨{gap:6px;font-size:13px}` +
        `§group¨{display:flex;flex-wrap:wrap;gap:5px;align-items:center;justify-content:center;¥}` +
        `§button¨,§input¨{±;min-height:32px;border-radius:5px;¤;¬¦controls);color:inherit;font:inherit;°0 9px;outline-offset:2px}` +
        // Flex centering also holds block-level icons, such as SVGs under Tailwind's preflight.
        `§button¨{display:inline-flex;align-items:center;justify-content:center;gap:4px;cursor:pointer;font-size:13px;line-height:1}` +
        `§button¨:enabled:hover{¬¦hover)}` +
        `§button¨:is(:disabled,[aria-disabled]){cursor:default;opacity:.52}` +
        `§select¨{display:inline-flex;align-items:center;justify-content:space-between;gap:8px;min-width:calc(¦select-width) + 38px);font-size:13px;cursor:pointer}` +
        `§select¨:hover{¬¦hover)}` +
        `§select¨[aria-expanded="true"]{border-color:¦accent)}` +
        // Shapes that fill their boxes, so that these are in the middle.
        `§select¨::after,§selectOption¨[aria-selected="true"]::after{content:"";flex:none;width:10px;height:6px;¬currentColor;clip-path:polygon(1px 0,5px 4px,9px 0,10px 1px,5px 6px,0 1px);forced-color-adjust:none}` +
        `§selectMenu¨{°4px;¤;border-radius:6px;¬¦controls);color:¦text);box-shadow:0 6px 20px ¦shadow);font-size:13px}` +
        `§selectOption¨{display:flex;align-items:center;justify-content:space-between;gap:14px;min-height:30px;°0 8px;border-radius:4px;white-space:nowrap;cursor:pointer}` +
        // Forced colors show the outline in place of the background.
        `§selectOption¨[data-active]{¬¦hover);outline:1px solid transparent}` +
        `§selectOption¨[aria-selected="true"]{color:¦accent);font-weight:600}` +
        `§selectOption¨[aria-selected="true"]::after{width:11px;height:8px;clip-path:polygon(1px 3px,4px 6px,10px 0,11px 1px,4px 8px,0 4px)}` +
        `§compactButton¨{width:32px;°0;font-size:19px}` +
        `§pageInput¨{width:46px;°0 3px;text-align:center}` +
        `§pageCount¨{white-space:nowrap}` +
        `§zoomLevel¨{min-width:46px;text-align:center}` +
        `§searchInput¨{min-width:0;flex:1 1 120px}` +
        `§searchStatus¨{¥}` +
        `§page¨{¬#fff;box-shadow:0 1px 5px ¦shadow)}` +
        `§sidebar¨{width:min(42%,212px);¬¦surface);border-inline-end:1px solid ¦border)}` +
        `§sidebarTabs¨{°6px;µ}` +
        `§sidebarTab¨{padding-inline:6px}` +
        `§sidebarTab¨[aria-pressed="true"],§thumbnailButton¨[aria-current="page"]{¬¦selected);color:¦accent)}` +
        `§thumbnailButton¨{°4px;gap:0;border:0;border-radius:0;¬transparent}` +
        `§thumbnailCanvas¨{¬#fff;box-shadow:0 1px 4px ¦shadow)}` +
        `§thumbnailNumber¨{margin-top:5px;¥}` +
        `§outlineList¨{list-style:none;margin:4px 0;°0 5px}` +
        `§outlineList¨ [data-pdf-part~="outlineList"]{padding-inline-start:13px}` +
        `§outlineItem¨>div{display:flex;align-items:start;gap:2px}` +
        `§outlineDisclosure¨,§outlineLink¨{border:0;¬transparent;min-height:28px;°4px}` +
        `§outlineLink¨{justify-content:start;text-align:start;line-height:1.35;overflow-wrap:anywhere}` +
        `§sidebarMessage¨{°6px 10px;color:¦muted)}` +
        `§exportControls¨{°6px;µ}` +
        `§pageOption¨{±;°4px}` +
        `§pageOption¨:hover{¬¦hover)}` +
        `§pageOption¨[aria-selected="true"]{¬¦selected);color:¦accent)}` +
        `§pageList¨:focus-visible [data-current]{outline:2px solid ¦accent);outline-offset:-2px}` +
        `§exportFooter¨,§invoiceFooter¨{display:grid;gap:6px;°6px;border-top:1px solid ¦border)}` +
        `§mergeList¨{list-style:none;margin:0;°0;display:grid;grid-template-columns:minmax(0,1fr);gap:4px;max-height:130px;overflow-y:auto}` +
        `§mergeItem¨{display:flex;align-items:center;gap:3px}` +
        `§mergeItem¨ button{width:26px;min-height:26px;font-size:15px}` +
        `§mergeName¨{flex:1;min-width:0;overflow:hidden;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;overflow-wrap:anywhere;font-size:13px;line-height:1.25}` +
        `§exportStatus¨{margin:0;text-align:center;font-size:13px;color:¦muted)}` +
        `§exportPagesButton¨{font-weight:600}` +
        `§annotationControls¨{°6px;µ}` +
        `§commentButton¨[aria-pressed="true"]{¬¦selected);color:¦accent)}` +
        `§annotationStatus¨{margin:0;°6px;text-align:center;font-size:13px;color:¦muted)}` +
        `§annotationList¨{list-style:none;margin:0;°0 6px}` +
        `§annotationItem¨{°6px 0;border-top:1px solid ¦border)}` +
        `§annotationHeader¨{display:flex;justify-content:space-between;align-items:center}` +
        `§annotationLink¨{border:0;¬transparent;min-height:26px;°0;font-weight:600;color:¦accent)}` +
        `§removeAnnotationButton¨{width:26px;min-height:26px;font-size:15px}` +
        `§annotationText¨{font-size:13px;line-height:1.35;overflow-wrap:anywhere;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:4;overflow:hidden}` +
        `§commentInput¨{display:block;width:100%;°5px 7px;font-size:13px;line-height:1.35;resize:vertical}` +
        `§commentMarker¨:focus-visible,§pageComment¨:focus-visible{outline:2px solid ¦accent);outline-offset:2px}` +
        `§message¨{min-height:100%;display:grid;place-items:center;°16px;±;text-align:center}` +
        `§pageMessage¨{°8px;text-align:center;color:#475569}` +
        `§progress¨{accent-color:¦accent)}` +
        `§passwordForm¨{display:grid;gap:8px;justify-items:start}` +
        `§passwordInput¨{max-width:100%}` +
        `§passwordButton¨{justify-self:start;font-weight:600}` +
        `§formField¨{±;color:¦text);outline-offset:1px}` +
        `§formField¨:focus-visible{outline:2px solid ¦accent)}` +
        `§formText¨,§formSelect¨{¤;border-radius:2px;¬¦controls);°0 2px}` +
        `§formCheckbox¨,§formRadio¨{accent-color:¦accent);margin:0}` +
        `§highlight¨{¬rgba(255,222,10,.5)}` +
        `§activeHighlight¨{¬rgba(255,136,0,.54)}` +
        `§textLayer¨ ::selection{color:transparent;¬rgba(59,130,246,.35)}` +
        `§link¨:hover{¬rgba(59,130,246,.15)}}`,
)}}`
