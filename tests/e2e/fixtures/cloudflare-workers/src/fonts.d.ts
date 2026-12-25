// Wrangler's Data rule imports font files as their bytes.
declare module '*.ttf' {
    const bytes: ArrayBuffer
    export default bytes
}
