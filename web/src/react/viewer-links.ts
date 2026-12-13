/** PDF actions must never become executable or local-file URLs in the host page. */
export function safeViewerLink(value: string): string | undefined {
    if (
        !/^(?:https?:\/\/|mailto:|tel:)/i.test(value) ||
        /[\p{Cc}\\]/u.test(value)
    )
        return undefined
    try {
        const url = new URL(value)
        if (url.username || url.password) return undefined
        return url.href
    } catch {
        return undefined
    }
}
