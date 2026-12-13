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

const darkPalette = `
  color-scheme: dark;
  --pdf-viewer-bg:#111827; --pdf-viewer-surface:#182235; --pdf-viewer-controls:#233048;
  --pdf-viewer-text:#e2e8f0; --pdf-viewer-muted:#b6c4d7; --pdf-viewer-border:#43526a;
  --pdf-viewer-hover:#334460; --pdf-viewer-selected:#203b61; --pdf-viewer-accent:#93c5fd;
  --pdf-viewer-shadow:#0008;
`

// Tailwind's utilities layer and ordinary unlayered CSS override the defaults.
// Scope every rule to a styled viewer, including when both modes share a page.
export const viewerCss = `@layer base {
[data-rentnerpdf-viewer="styled"] {
  color-scheme: light;
  --pdf-viewer-bg:#e8edf4; --pdf-viewer-surface:#f8fafc; --pdf-viewer-controls:#fff;
  --pdf-viewer-text:#1e293b; --pdf-viewer-muted:#475569; --pdf-viewer-border:#cbd5e1;
  --pdf-viewer-hover:#e2e8f0; --pdf-viewer-selected:#dbeafe; --pdf-viewer-accent:#1d4ed8;
  --pdf-viewer-shadow:#17203330;
  height: min(70vh, 640px); min-height: 160px; overflow: hidden;
  border: 1px solid var(--pdf-viewer-border); border-radius: 8px;
  background:var(--pdf-viewer-bg); color:var(--pdf-viewer-text);
  font: 14px system-ui, sans-serif; box-sizing: border-box;
}
[data-rentnerpdf-viewer="styled"][data-pdf-theme="dark"] { ${darkPalette} }
@media (prefers-color-scheme:dark) {
  [data-rentnerpdf-viewer="styled"][data-pdf-theme="auto"] { ${darkPalette} }
}
:where([data-rentnerpdf-viewer="styled"]) {
  & [data-pdf-part~="toolbar"],
  & [data-pdf-part~="searchBar"] {
    display: flex; flex-wrap: wrap; align-items: center; flex-shrink: 0;
    gap:6px 16px; padding:7px 10px; background:var(--pdf-viewer-surface);
    border-bottom:1px solid var(--pdf-viewer-border);
  }
  & [data-pdf-part~="toolbar"] { justify-content:center }
  & [data-pdf-part~="searchBar"] { gap:6px; font-size:13px }
  & [data-pdf-part~="group"] {
    display:flex; flex-wrap:wrap; gap:5px; align-items:center; justify-content:center;
    font-variant-numeric:tabular-nums;
  }
  & [data-pdf-part~="button"],
  & [data-pdf-part~="input"] {
    box-sizing:border-box; min-height:32px; border-radius:5px;
    border:1px solid var(--pdf-viewer-border);
    background:var(--pdf-viewer-controls); color:inherit; font:inherit; padding:0 9px; outline-offset:2px;
  }
  & [data-pdf-part~="button"] {
    cursor:pointer; font-size:13px; line-height:1;
  }
  & [data-pdf-part~="button"]:enabled:hover { background:var(--pdf-viewer-hover) }
  & [data-pdf-part~="button"]:disabled { cursor:default; opacity:.52 }
  & [data-pdf-part~="compactButton"] { width:32px; padding:0; font-size:19px }
  & [data-pdf-part~="pageInput"] { width:46px; padding:0 3px; text-align:center }
  & [data-pdf-part~="pageCount"] { white-space:nowrap }
  & [data-pdf-part~="zoomLevel"] { min-width:46px; text-align:center }
  & [data-pdf-part~="searchInput"] { min-width:0; flex:1 1 120px }
  & [data-pdf-part~="searchStatus"] { font-variant-numeric:tabular-nums }
  & [data-pdf-part~="page"] { background:#fff; box-shadow:0 1px 5px var(--pdf-viewer-shadow) }
  & [data-pdf-part~="sidebar"] {
    width:min(42%, 192px); background:var(--pdf-viewer-surface);
    border-inline-end:1px solid var(--pdf-viewer-border);
  }
  & [data-pdf-part~="sidebarTabs"] {
    padding:6px; border-bottom:1px solid var(--pdf-viewer-border);
  }
  & [data-pdf-part~="sidebarTab"] { padding-inline:6px }
  & [data-pdf-part~="sidebarTab"][aria-pressed="true"],
  & [data-pdf-part~="thumbnailButton"][aria-current="page"] {
    background:var(--pdf-viewer-selected); color:var(--pdf-viewer-accent);
  }
  & [data-pdf-part~="thumbnailButton"] { padding:4px; border:0; border-radius:0; background:transparent }
  & [data-pdf-part~="thumbnailCanvas"] { background:#fff; box-shadow:0 1px 4px var(--pdf-viewer-shadow) }
  & [data-pdf-part~="thumbnailNumber"] { margin-top:5px; font-variant-numeric:tabular-nums }
  & [data-pdf-part~="outlineList"] { list-style:none; margin:4px 0; padding:0 5px }
  & [data-pdf-part~="outlineList"] [data-pdf-part~="outlineList"] { padding-inline-start:13px }
  & [data-pdf-part~="outlineItem"] > div { display:flex; align-items:start; gap:2px }
  & [data-pdf-part~="outlineDisclosure"],
  & [data-pdf-part~="outlineLink"] { border:0; background:transparent; min-height:28px; padding:4px }
  & [data-pdf-part~="outlineLink"] { text-align:start; line-height:1.35; overflow-wrap:anywhere }
  & [data-pdf-part~="sidebarMessage"] { padding:6px 10px; color:var(--pdf-viewer-muted) }
  & [data-pdf-part~="message"] {
    min-height:100%; display:grid; place-items:center; padding:16px; box-sizing:border-box; text-align:center;
  }
  & [data-pdf-part~="pageMessage"] { padding:8px; text-align:center; color:#475569 }
  & [data-pdf-part~="progress"] { accent-color:var(--pdf-viewer-accent) }
  & [data-pdf-part~="passwordForm"] { display:grid; gap:8px; justify-items:start }
  & [data-pdf-part~="passwordInput"] { max-width:100% }
  & [data-pdf-part~="passwordButton"] { justify-self:start; font-weight:600 }
  & [data-pdf-part~="formField"] {
    box-sizing:border-box; color:var(--pdf-viewer-text); outline-offset:1px;
  }
  & [data-pdf-part~="formField"]:focus-visible { outline:2px solid var(--pdf-viewer-accent) }
  & [data-pdf-part~="formText"],
  & [data-pdf-part~="formSelect"] {
    border:1px solid var(--pdf-viewer-border); border-radius:2px;
    background:var(--pdf-viewer-controls); padding:0 2px;
  }
  & [data-pdf-part~="formCheckbox"],
  & [data-pdf-part~="formRadio"] { accent-color:var(--pdf-viewer-accent); margin:0 }
  & [data-pdf-part~="highlight"] { background:rgba(255,222,10,.5) }
  & [data-pdf-part~="activeHighlight"] { background:rgba(255,136,0,.54) }
  & [data-pdf-part~="textLayer"] ::selection { color:transparent; background:rgba(59,130,246,.35) }
  & [data-pdf-part~="link"]:hover { background:rgba(59,130,246,.15) }
}
}`
