/**
 * The same URL, but another value for a component after each refresh:
 * requests leave out the fragment, which can have a `#` of its own.
 */
export function refreshedUrl(url: string, refreshes: number): string {
    return refreshes === 0 ? url : `${url}#${refreshes}`
}
