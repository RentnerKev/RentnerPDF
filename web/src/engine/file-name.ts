/** A name that every system can save a file under. */
export function safeFileName(name: string): string {
    // `Cs` are halves of characters, which no header or file name can hold.
    return name.replace(/[\\/:*?"<>|\p{Cc}\p{Cs}]/gu, '_').trim()
}
