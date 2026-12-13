import type { PdfViewerClassNames, PdfViewerPart } from './Types/viewer.ts'

/** Keep slot attributes stable for plain CSS as well as utility classes. */
export function viewerParts(
    classNames?: PdfViewerClassNames,
    className?: string,
) {
    return (...keys: PdfViewerPart[]) => ({
        'data-pdf-part': keys.join(' '),
        className:
            [
                keys[0] === 'root' ? className : undefined,
                ...keys.map((key) => classNames?.[key]),
            ]
                .filter(Boolean)
                .join(' ') || undefined,
    })
}

export type ViewerPart = ReturnType<typeof viewerParts>

// Tailwind's utilities layer and ordinary unlayered CSS override the defaults.
// Scope every rule to a styled viewer, including when both modes share a page.
export const viewerCss = `@layer base {
[data-rentnerpdf-viewer="styled"] {
  height: min(70vh, 640px); min-height: 160px; overflow: hidden;
  border: 1px solid #cbd5e1; border-radius: 8px; background: #e8edf4; color: #1e293b;
  font: 14px system-ui, sans-serif; box-sizing: border-box;
}
:where([data-rentnerpdf-viewer="styled"]) {
  & [data-pdf-part~="toolbar"],
  & [data-pdf-part~="searchBar"] {
    display: flex; flex-wrap: wrap; align-items: center; flex-shrink: 0;
    gap: 6px 16px; padding: 7px 10px; background:#f8fafc; border-bottom: 1px solid #cbd5e1;
  }
  & [data-pdf-part~="toolbar"] { justify-content:center }
  & [data-pdf-part~="searchBar"] { gap:6px; font-size:13px }
  & [data-pdf-part~="group"] {
    display:flex; flex-wrap:wrap; gap:5px; align-items:center; justify-content:center;
    font-variant-numeric:tabular-nums;
  }
  & [data-pdf-part~="button"],
  & [data-pdf-part~="input"] {
    box-sizing:border-box; min-height:32px; border-radius:5px; border:1px solid #cbd5e1;
    background:#fff; color:inherit; font:inherit; padding:0 9px; outline-offset:2px;
  }
  & [data-pdf-part~="button"] {
    cursor:pointer; font-size:13px; line-height:1;
  }
  & [data-pdf-part~="button"]:enabled:hover { background:#e2e8f0 }
  & [data-pdf-part~="button"]:disabled { cursor:default; opacity:.52 }
  & [data-pdf-part~="compactButton"] { width:32px; padding:0; font-size:19px }
  & [data-pdf-part~="pageInput"] { width:46px; padding:0 3px; text-align:center }
  & [data-pdf-part~="pageCount"] { white-space:nowrap }
  & [data-pdf-part~="zoomLevel"] { min-width:46px; text-align:center }
  & [data-pdf-part~="searchInput"] { min-width:0; flex:1 1 120px }
  & [data-pdf-part~="searchStatus"] { font-variant-numeric:tabular-nums }
  & [data-pdf-part~="page"] { background:#fff; box-shadow:0 1px 5px #17203330 }
  & [data-pdf-part~="message"] {
    min-height:100%; display:grid; place-items:center; padding:16px; box-sizing:border-box; text-align:center;
  }
  & [data-pdf-part~="pageMessage"] { padding:8px; text-align:center; color:#475569 }
  & [data-pdf-part~="highlight"] { background:rgba(255,222,10,.5) }
  & [data-pdf-part~="activeHighlight"] { background:rgba(255,136,0,.54) }
  & [data-pdf-part~="textLayer"] ::selection { color:transparent; background:rgba(59,130,246,.35) }
  & [data-pdf-part~="link"]:hover { background:rgba(59,130,246,.15) }
}
}`
