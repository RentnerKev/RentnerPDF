//! Thai and Lao: the vowel SARA AM and its marks.

use super::Scalar;

pub(super) fn thai(items: &mut Vec<Scalar>) {
    if !items
        .iter()
        .any(|item| matches!(item.ch, '\u{0E33}' | '\u{0EB3}'))
    {
        return;
    }
    let mut reordered: Vec<Scalar> = Vec::with_capacity(items.len());
    for mut item in items.drain(..) {
        let (mark, letter) = match item.ch {
            '\u{0E33}' => ('\u{0E4D}', '\u{0E32}'),
            '\u{0EB3}' => ('\u{0ECD}', '\u{0EB2}'),
            _ => {
                reordered.push(item);
                continue;
            }
        };
        let end = reordered.len();
        let mut put = end;
        while put > 0
            && matches!(reordered[put - 1].ch, '\u{0E48}'..='\u{0E4B}' | '\u{0EC8}'..='\u{0ECB}')
        {
            put -= 1;
        }
        let cluster = put
            .checked_sub(1)
            .map_or(item.cluster, |index| reordered[index].cluster);
        for tone in &mut reordered[put..end] {
            tone.cluster = cluster;
        }
        reordered.insert(
            put,
            Scalar {
                ch: mark,
                cluster,
                ..item
            },
        );
        item.ch = letter;
        item.cluster = cluster;
        reordered.push(item);
    }
    *items = reordered;
}
