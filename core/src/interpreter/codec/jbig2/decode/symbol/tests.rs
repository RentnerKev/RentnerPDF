use super::header::{HuffmanTableSelection, SymbolDictionaryFlags};
use super::*;
use crate::interpreter::codec::jbig2::decode::{
    AdaptiveTemplatePixel, RefinementTemplate, Template,
};
use crate::interpreter::codec::jbig2::error::DecodeError;

const REEXPORTED: usize = 1000;

// A Huffman-coded dictionary with the standard tables and without refinements.
fn huffman_header(exported: u32, new: u32, data: &[u8]) -> SymbolDictionaryHeader<'_> {
    SymbolDictionaryHeader {
        flags: SymbolDictionaryFlags {
            use_huffman: true,
            use_refagg: false,
            delta_height_table: HuffmanTableSelection::TableB4,
            delta_width_table: HuffmanTableSelection::TableB2,
            collective_bitmap_size_table: HuffmanTableSelection::TableB1,
            aggregate_instance_table: HuffmanTableSelection::TableB1,
            bitmap_context_used: false,
            bitmap_context_retained: false,
            template: Template::Template0,
            refinement_template: RefinementTemplate::Template0,
        },
        adaptive_template_pixels: [AdaptiveTemplatePixel::default(); 4],
        refinement_at_pixels: Vec::new(),
        num_exported_symbols: exported,
        num_new_symbols: new,
        data,
    }
}

// A dictionary without new symbols that exports its 1000 input symbols: the export runs
// 0 (`00000` in table B.1) and 1000 (`110` and 728 in 16 bits).
fn reexport(budget: &mut MemoryBudget) -> Result<SymbolDictionary> {
    let symbol = Arc::new(Bitmap::new(1, 1, &mut MemoryBudget::new(usize::MAX))?);
    let input = vec![&symbol; REEXPORTED];
    let header = huffman_header(REEXPORTED as u32, 0, &[0x06, 0x02, 0xD8]);

    decode(&header, &input, &[], None, budget)
}

fn rows(bitmap: &Bitmap) -> Vec<String> {
    (0..bitmap.height)
        .map(|y| {
            (0..bitmap.width)
                .map(|x| char::from(b'0' + bitmap.get_pixel(x, y)))
                .collect()
        })
        .collect()
}

// Two symbols of height 2 (`10` in table B.4) and widths 5 and 7 (`1110010` and `110` in
// B.2, then `111111`), whose uncompressed collective bitmap (`00000` in B.1) has two
// rows of 12 pixels with set padding bits; both are exported (runs 0 and 2 in B.1).
#[test]
fn uncompressed_collective_bitmaps_are_cut_into_symbols() {
    let data = [0xB9, 0x6F, 0xC0, 0x8C, 0x10, 0x73, 0xEF, 0x00, 0x80];
    let header = huffman_header(2, 2, &data);

    let dictionary = decode(&header, &[], &[], None, &mut MemoryBudget::new(usize::MAX));
    let symbols = dictionary.unwrap().exported_symbols;
    assert_eq!(rows(&symbols[0]), ["10001", "01110"]);
    assert_eq!(rows(&symbols[1]), ["1000001", "0111110"]);
}

// Dictionaries that re-export the symbols of the dictionaries they refer to hold a list
// of them each, which the page budget pays for.
#[test]
fn reexported_symbols_are_charged_and_retained() {
    let list = REEXPORTED * size_of::<Arc<Bitmap>>();

    let mut budget = MemoryBudget::new(list - 1);
    let error = reexport(&mut budget).err();
    assert_eq!(error, Some(DecodeError::MemoryLimitExceeded));

    let mut budget = MemoryBudget::new(list);
    let dictionary = reexport(&mut budget).unwrap();
    assert_eq!(dictionary.exported_symbols.len(), REEXPORTED);
    assert_eq!(budget.retained(), list);
}
