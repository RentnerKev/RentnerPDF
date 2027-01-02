// What the WebAssembly modules of the viewer worker export.

export interface ModuleExports {
    readonly memory: { readonly buffer: ArrayBuffer }
    rpdf_viewer_abi_version(): number
    rpdf_viewer_input(length: number): number
    rpdf_viewer_content_ptr(): number
    rpdf_viewer_content_len(): number
    rpdf_viewer_release_content(): void
}

export interface ViewerExports extends ModuleExports {
    rpdf_viewer_take_missing(): number
    rpdf_viewer_outline(): number
    rpdf_viewer_page_count(): number
    rpdf_viewer_page_width(index: number): number
    rpdf_viewer_page_height(index: number): number
    rpdf_viewer_initial_view(part: number): number
    rpdf_viewer_page_content(index: number): number
    rpdf_viewer_render(index: number, scale: number): number
    rpdf_viewer_frame_width(): number
    rpdf_viewer_frame_height(): number
    rpdf_viewer_frame_ptr(): number
    rpdf_viewer_release_frame(): void
    rpdf_viewer_close(): void
}

export interface PdfExports extends ViewerExports, ImageReader {
    rpdf_viewer_open(): number
    rpdf_viewer_open_decrypted(): number
    rpdf_viewer_is_encrypted(): number
    rpdf_viewer_invoice(): number
    rpdf_viewer_render_transparent(index: number, scale: number): number
    rpdf_viewer_missing_fonts(): number
    rpdf_viewer_standard_font(slot: number): number
}

export interface LayoutExports extends ViewerExports {
    rpdf_viewer_add_font(isDefault: number): number
    rpdf_viewer_add_font_fallback(): number
    rpdf_viewer_add_asset(): number
    rpdf_viewer_take_missing_dictionaries(): number
    rpdf_viewer_add_dictionary(slot: number): number
    rpdf_viewer_open_layout(): number
    rpdf_viewer_unpack_font(): number
    rpdf_viewer_shape(): number
}

/** Saves changes to a PDF. */
export interface WriterExports extends ModuleExports {
    rpdf_viewer_open(): number
    rpdf_viewer_form_font(isSupplied: number): number
    rpdf_viewer_form_text(): number
    rpdf_viewer_annotations(): number
    rpdf_viewer_fill(): number
}

/** What the reader exports for its images. */
export interface ImageReader {
    readonly memory: { readonly buffer: ArrayBuffer }
    /** The place for a decoded image of this length, or 0 without memory. */
    rpdf_viewer_image(length: number): number
}

export interface LayoutBytes {
    readonly ir: Uint8Array
    readonly assets: readonly Uint8Array[]
    /** Font files in registration order and whether they are defaults. */
    readonly fonts: readonly (readonly [Uint8Array, boolean])[]
}
