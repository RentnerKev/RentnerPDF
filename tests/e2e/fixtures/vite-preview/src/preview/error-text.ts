import { RentnerPdfError } from '@rentnerkev/pdf'

/** The code of an error of RentnerPDF, or the text of another one. */
export function errorText(error: unknown): string {
    return error instanceof RentnerPdfError
        ? error.code
        : error === undefined
          ? ''
          : String(error)
}
