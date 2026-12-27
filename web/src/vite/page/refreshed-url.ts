/**
 * The same URL, but another value for a component after each refresh:
 * requests leave out the fragment.
 */
export function refreshedUrl(url: string, refreshes: number): string {
    return refreshes === 0 ? url : `${url.split('#', 1)[0]}#${refreshes}`
}
