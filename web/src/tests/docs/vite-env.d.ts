// What the types of `vite/client` say about the imports in the guides: the
// text of a file with `?raw`, and a file as a `data:` URL with `?inline`.
declare module '*?raw' {
    const text: string
    export default text
}
declare module '*?inline' {
    const url: string
    export default url
}
