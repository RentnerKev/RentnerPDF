// `src/fonts.d.ts` of the Cloudflare Workers recipe: Wrangler's Data rule
// imports font files as their bytes.

// #region fonts
declare module '*.ttf' {
    const bytes: ArrayBuffer
    export default bytes
}

declare module '*.woff2' {
    const bytes: ArrayBuffer
    export default bytes
}
// #endregion fonts
