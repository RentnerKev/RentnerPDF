import { useCallback, useState } from 'react'
import { downloadBlob } from '../../PdfViewer/viewer-files.ts'
import { attachmentBytes, savedFile } from '../invoice-attachment.ts'
import type {
    InvoiceAttachmentFile,
    InvoiceAttachmentLogicResult,
    InvoiceAttachmentProps,
} from '../Types/invoice-attachment.types.ts'

export function useInvoiceAttachmentLogic({
    part: { text },
    attachment,
    onError,
}: InvoiceAttachmentProps): InvoiceAttachmentLogicResult {
    // The message belongs to the file, not to its place in the invoice.
    const [damaged, setDamaged] = useState<InvoiceAttachmentFile>()
    const { name, type } = savedFile(
        attachment,
        text('attachmentName', 'attachment'),
    )

    const handleDownload = useCallback(() => {
        try {
            const bytes = attachmentBytes(attachment.content)
            setDamaged(bytes ? undefined : attachment)
            if (!bytes)
                throw new Error(
                    'A file embedded in the invoice is not valid Base64',
                )
            downloadBlob(new Blob([bytes], { type }), name)
        } catch (error) {
            onError?.(error)
        }
    }, [attachment, name, type, onError])

    return {
        state: { name, isDamaged: damaged === attachment },
        handler: { handleDownload },
    }
}
