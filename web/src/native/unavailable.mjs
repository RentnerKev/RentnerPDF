function unavailable() {
    throw new Error('The native RentnerPDF binding requires Node.js or Bun')
}

export default {
    loadLibrary: unavailable,
    loadOptionalBinding: unavailable,
    loadLocalBinding: unavailable,
}
