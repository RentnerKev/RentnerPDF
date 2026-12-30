//! Where the icons of notes are, and that they change nothing else. The
//! default text is 12 pt tall on 18 pt lines, with its baseline at 13.66 pt.

use super::paint::prepared;
use super::try_lay_out;
use crate::display::{DisplayItem, DisplayList, DisplayPage};
use crate::limits::Limits;

const ICON: f32 = 12.0;

fn document(page: &str, children: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":100}}{page},"children":[{children}]}}]}}"#
    )
}

fn paint(children: &str) -> DisplayList {
    prepared(&document("", children))
}

fn text(class: &str, parts: &str) -> String {
    format!(r#"{{"t":"text","className":"{class}","text":[{parts}]}}"#)
}

fn note(text: &str) -> String {
    format!(r#"{{"t":"note","text":"{text}"}}"#)
}

/// The texts of the notes with the left and top edges of their icons.
fn notes_of(page: &DisplayPage) -> Vec<(&str, f32, f32)> {
    page.notes
        .iter()
        .map(|area| (&*area.note.text, area.x, area.y))
        .collect()
}

#[track_caller]
fn assert_notes(page: &DisplayPage, expected: &[(&str, f32, f32)]) {
    let notes = notes_of(page);
    let is_close = |note: &(&str, f32, f32), expected: &(&str, f32, f32)| {
        note.0 == expected.0
            && (note.1 - expected.1).abs() < 0.1
            && (note.2 - expected.2).abs() < 0.1
    };
    assert!(
        notes.len() == expected.len()
            && notes
                .iter()
                .zip(expected)
                .all(|(note, expected)| is_close(note, expected)),
        "{notes:?}\n{expected:?}"
    );
}

/// Every glyph with its place.
fn glyphs(list: &DisplayList) -> Vec<(usize, String, f32, f32)> {
    let mut all = Vec::new();
    for (index, page) in list.pages.iter().enumerate() {
        for run in page.glyph_runs() {
            all.push((index, run.text.to_owned(), run.x, run.baseline));
        }
    }
    all
}

/// The right edge of the text that `class` shows for `content`.
fn width_of(class: &str, content: &str) -> f32 {
    let list = prepared(&document(
        "",
        &format!(
            r#"{{"t":"view","className":"items-start flex","children":[
                {{"t":"view","className":"bg-black","children":[
                    {{"t":"text","className":"whitespace-pre {class}","text":"{content}"}}]}}]}}"#
        ),
    ));
    let found = list.pages[0].items.iter().find_map(|item| match item {
        DisplayItem::Rect(rect) => Some(rect.width),
        _ => None,
    });
    found.expect("a background")
}

#[test]
fn a_note_is_next_to_the_text_before_it() {
    let list = paint(&text(
        "",
        &format!(r#""One",{},{}," two",{}"#, note("a"), note("b"), note("c")),
    ));
    let one = width_of("", "One");
    let all = width_of("", "One two");
    assert_notes(
        &list.pages[0],
        &[
            // Half an em above the baseline.
            ("a", one, 0.0),
            ("b", one + ICON, 0.0),
            ("c", all, 0.0),
        ],
    );
    let list = paint(&text(
        "mt-10",
        &format!(
            r#""One ",{{"t":"span","className":"text-[24px]","text":["two",{}]}},{}"#,
            note("large"),
            note("small"),
        ),
    ));
    let notes = notes_of(&list.pages[0]);
    let baseline = glyphs(&list)[0].3;
    assert!(
        (notes[0].2 - (baseline - 9.0 - ICON)).abs() < 0.1,
        "{notes:?}"
    );
    assert!(
        (notes[1].2 - (baseline - 6.0 - ICON)).abs() < 0.1,
        "{notes:?}"
    );
    assert!((notes[1].1 - notes[0].1 - ICON).abs() < 0.1, "{notes:?}");
}

#[test]
fn notes_change_nothing_in_a_text() {
    let words = "AV office Wave to-day extraordinary supercalifragilistic To";
    for class in [
        "",
        "text-justify",
        "text-center",
        "text-pretty",
        "text-balance",
        "truncate",
        "line-clamp-2",
        "hyphens-auto",
        "break-all",
        "whitespace-pre-line",
        "tracking-widest",
        "indent-8",
    ] {
        let plain = paint(&text(class, &format!(r#""{words}""#)));
        for at in 0..=words.len() {
            let (before, after) = words.split_at(at);
            let list = paint(&text(
                class,
                &format!(r#""{before}",{},"{after}""#, note("n")),
            ));
            assert_eq!(glyphs(&list), glyphs(&plain), "{class} {at}");
            assert_eq!(list.pages.len(), plain.pages.len());
            let count: usize = list.pages.iter().map(|page| page.notes.len()).sum();
            assert_eq!(count, 1, "{class} {at}");
        }
    }
}

#[test]
fn a_note_goes_with_the_line_of_its_text() {
    let line = |index: usize| format!(r#""Line {index}",{},"\n""#, note(&index.to_string()));
    let lines: Vec<_> = (0..8).map(line).collect();
    let list = prepared(&document(
        r#","className":"p-[6pt]""#,
        &text("whitespace-pre-line", &lines.join(",")),
    ));
    let width = width_of("", "Line 0");
    let shown: Vec<_> = list
        .pages
        .iter()
        .map(|page| {
            assert!(
                page.notes
                    .iter()
                    .all(|area| (area.x - 6.0 - width).abs() < 0.3)
            );
            notes_of(page)
                .into_iter()
                .map(|(text, _, y)| (text.to_owned(), y.round()))
                .collect::<Vec<_>>()
        })
        .collect();
    let all: Vec<_> = shown.iter().flatten().map(|(text, _)| &**text).collect();
    assert_eq!(all, ["0", "1", "2", "3", "4", "5", "6", "7"]);
    assert_eq!(shown.len(), 2, "{shown:?}");
    for page in shown {
        let tops: Vec<_> = page.iter().map(|&(_, y)| y).collect();
        for (index, top) in tops.into_iter().enumerate() {
            let line = u8::try_from(index).unwrap();
            assert!(
                (top - (1.5 + 18.0 * f32::from(line))).abs() < 0.6,
                "{page:?}"
            );
        }
    }
}

#[test]
fn spaces_that_stay_are_in_front_of_a_note() {
    for (class, before) in [
        ("whitespace-pre", "A   "),
        ("whitespace-pre", "A\\tB\\t"),
        ("whitespace-pre-wrap", "A  B  "),
        ("", "A\u{a0}\u{a0}"),
        ("", "A\u{3000}"),
    ] {
        let parts = format!(r#""{before}",{},"C""#, note("n"));
        let list = paint(&text(class, &parts));
        assert_notes(&list.pages[0], &[("n", width_of("", before), 0.0)]);
    }
    // White space that collapses is behind the note.
    for class in ["", "whitespace-nowrap", "whitespace-pre-line"] {
        let parts = format!(r#""A   ",{},"  C""#, note("n"));
        let list = paint(&text(class, &parts));
        assert_notes(&list.pages[0], &[("n", width_of("", "A"), 0.0)]);
    }
    // Each span has its own rule.
    let parts = format!(
        r#""A  ",{{"t":"span","className":"whitespace-pre","text":["  ",{}]}},{},"C""#,
        note("a"),
        note("b"),
    );
    let list = paint(&text("", &parts));
    let x = width_of("", "A   ");
    assert_notes(&list.pages[0], &[("a", x, 0.0), ("b", x + ICON, 0.0)]);
}

#[test]
fn a_note_is_after_the_hyphen_of_its_line() {
    let parts = format!(r#""Silben\u00ad",{},"trennung""#, note("n"));
    let list = paint(&text("w-[60pt]", &parts));
    assert_notes(&list.pages[0], &[("n", width_of("", "Silben-"), 0.0)]);
    // The same place without a break in the word.
    let list = paint(&text("", &parts));
    assert_notes(&list.pages[0], &[("n", width_of("", "Silben"), 0.0)]);
}

#[test]
fn notes_at_the_edge_of_the_page_stay_next_to_each_other() {
    let parts = format!(r#""End",{},{},{}"#, note("a"), note("b"), note("c"));
    let list = paint(&text("text-right", &parts));
    assert_notes(
        &list.pages[0],
        &[("a", 164.0, 0.0), ("b", 176.0, 0.0), ("c", 188.0, 0.0)],
    );
    let parts = format!(r#""\u05d0\u05d1",{},{}"#, note("a"), note("b"));
    let list = paint(&text("text-left", &parts));
    let notes = notes_of(&list.pages[0]);
    assert_eq!((notes[0].1, notes[1].1), (12.0, 0.0), "{notes:?}");
    // Notes of other places have their own way back.
    let box_notes = r#""notes":[{"text":"1"},{"text":"2"}]"#;
    let list = paint(&format!(
        r#"{{"t":"view","className":"absolute left-[190pt] top-[95pt] w-[40pt] h-[20pt]",{box_notes}}},
        {{"t":"view","className":"absolute left-[150pt] top-[10pt] w-[100pt] h-[20pt]",{box_notes}}}"#
    ));
    assert_notes(
        &list.pages[0],
        &[
            ("1", 188.0, 88.0),
            ("2", 174.0, 88.0),
            ("1", 188.0, 12.0),
            ("2", 174.0, 12.0),
        ],
    );
}

#[test]
fn a_note_in_text_that_is_cut_off_is_at_the_end_of_the_line() {
    let list = paint(&text(
        "truncate w-[60pt]",
        &format!(r#""A text that is too long",{}," for its box""#, note("n")),
    ));
    let page = &list.pages[0];
    let (_, x, _) = notes_of(page)[0];
    assert!(x > 45.0 && x <= 60.1, "{x}");
}

#[test]
fn a_note_is_visible_with_the_end_of_its_text() {
    // The text ends where the clip does, and the icon would start there.
    let parts = format!(r#""1.200,00",{}"#, note("n"));
    let list = paint(&text("overflow-hidden text-right", &parts));
    assert_eq!(notes_of(&list.pages[0]).len(), 1);
    let truncated = text("truncate", &format!(r#""Word",{}"#, note("n")));
    let list = paint(&format!(
        r#"{{"t":"view","className":"flex flex-row","children":[{truncated}]}}"#
    ));
    assert_eq!(notes_of(&list.pages[0]).len(), 1);
}

#[test]
fn many_notes_in_one_text_are_where_their_text_ends() {
    let word = "ab ";
    let count = 24;
    let parts: Vec<_> = (0..count)
        .map(|index| format!(r#""{word}",{}"#, note(&index.to_string())))
        .collect();
    let list = paint(&text("w-[90pt] text-[8pt] text-justify", &parts.join(",")));
    let page = &list.pages[0];
    let notes = notes_of(page);
    assert_eq!(notes.len(), count);
    // Each one is found as if it were the only one.
    for index in [0, 1, 7, 20, count - 1] {
        let parts: Vec<_> = (0..count)
            .map(|part| {
                if part == index {
                    format!(r#""{word}",{}"#, note("n"))
                } else {
                    format!(r#""{word}""#)
                }
            })
            .collect();
        let alone = paint(&text("w-[90pt] text-[8pt] text-justify", &parts.join(",")));
        let (_, x, y) = notes_of(&alone.pages[0])[0];
        assert!(
            (notes[index].1 - x).abs() < 0.05 && (notes[index].2 - y).abs() < 0.05,
            "{index}: {:?} {x} {y}",
            notes[index]
        );
    }
}

#[test]
fn a_note_in_a_text_from_right_to_left_is_on_its_left() {
    let parts = format!(r#""One",{}"#, note("n"));
    // The word itself still runs to the right.
    let list = paint(&format!(r#"{{"t":"text","dir":"rtl","text":[{parts}]}}"#));
    assert_notes(&list.pages[0], &[("n", 200.0 - ICON, 0.0)]);
    let list = paint(&format!(
        r#"{{"t":"text","dir":"rtl","text":[{}]}}"#,
        note("n")
    ));
    assert_eq!(list.pages[0].notes.len(), 1);
}

#[test]
fn notes_of_boxes_are_in_the_top_right_corner() {
    let notes = r#""notes":[{"text":"1"},{"text":"2"},{"text":"3"}]"#;
    let list = paint(&format!(
        r#"{{"t":"view","className":"mt-[10pt] ml-[20pt] w-[30pt] h-[40pt] p-4 border",{notes}}}"#
    ));
    assert_notes(
        &list.pages[0],
        &[("1", 36.0, 12.0), ("2", 22.0, 12.0), ("3", 36.0, 26.0)],
    );
    let list = prepared(&document(
        &format!(r#","className":"p-[30pt]",{notes}"#),
        "",
    ));
    assert_notes(
        &list.pages[0],
        &[("1", 176.0, 12.0), ("2", 162.0, 12.0), ("3", 148.0, 12.0)],
    );
}

#[test]
fn a_box_or_page_shows_its_notes_once() {
    let children = r#"{"t":"view","notes":[{"text":"box"}],"children":[
        {"t":"view","className":"h-[80pt]"},{"t":"view","className":"h-[80pt]"}]}"#;
    let list = prepared(&document(r#","notes":[{"text":"page"}]"#, children));
    assert_eq!(list.pages.len(), 2);
    assert_eq!(
        notes_of(&list.pages[0])
            .iter()
            .map(|note| note.0)
            .collect::<Vec<_>>(),
        ["page", "box"]
    );
    assert!(list.pages[1].notes.is_empty());
}

#[test]
fn a_repeated_row_has_its_notes_only_once() {
    let row = r#"{"t":"row","children":[{"t":"cell","children":[{"t":"text","text":"Row"}]}]}"#;
    let rows = [row; 9].join(",");
    let head = format!(
        r#"{{"t":"row","header":true,"children":[{{"t":"cell","notes":[{{"text":"cell"}}],"children":[{{"t":"text","text":["Head",{}]}}]}}]}}"#,
        note("text")
    );
    let list = paint(&format!(
        r#"{{"t":"table","repeatHeader":true,"children":[{head},{rows}]}}"#
    ));
    assert!(list.pages.len() > 1);
    let counts: Vec<_> = list.pages.iter().map(|page| page.notes.len()).collect();
    assert_eq!(counts.iter().sum::<usize>(), 2, "{counts:?}");
    assert_eq!(counts[0], 2);
}

#[test]
fn notes_of_headers_are_on_all_of_their_pages() {
    let header = format!(
        r#","header":{}"#,
        text("", &format!(r#""Head",{}"#, note("n")))
    );
    let numbered = format!(
        r#","header":{}"#,
        text(
            "",
            &format!(r#""Page ",{{"t":"pageNumber"}},{}"#, note("n"))
        )
    );
    for header in [header, numbered] {
        let list = prepared(&document(
            &header,
            r#"{"t":"view","className":"h-[80pt]"},{"t":"view","className":"h-[80pt]"}"#,
        ));
        assert_eq!(list.pages.len(), 2);
        for page in &list.pages {
            assert_eq!(notes_of(page).len(), 1, "{header}");
        }
    }
}

#[test]
fn hidden_texts_and_boxes_have_no_notes() {
    let list = paint(&format!(
        r#"{{"t":"view","className":"invisible","notes":[{{"text":"1"}}],"children":[
            {{"t":"text","text":["Text",{}]}},
            {{"t":"text","className":"visible","text":["Text",{}]}}]}},
           {{"t":"text","text":["Text",{{"t":"span","className":"invisible","text":[{}]}}]}},
           {{"t":"view","className":"h-[10pt] w-[50pt] overflow-hidden","children":[
            {{"t":"text","className":"mt-[40pt]","text":["Text",{}]}}]}}"#,
        note("2"),
        note("3"),
        note("4"),
        note("5"),
    ));
    let shown: Vec<_> = notes_of(&list.pages[0]).iter().map(|note| note.0).collect();
    assert_eq!(shown, ["3"]);
}

#[test]
fn icons_stay_on_the_page_and_upright() {
    let list = paint(&format!(
        r#"{{"t":"text","className":"text-right","text":["Text",{}]}}"#,
        note("n")
    ));
    assert_notes(&list.pages[0], &[("n", 200.0 - ICON, 0.0)]);
    let list = paint(
        r#"{"t":"view","className":"m-[20pt] size-[40pt] rotate-90","notes":[{"text":"n"}]}"#,
    );
    // The top right corner is at the bottom right after a quarter turn.
    assert_notes(&list.pages[0], &[("n", 46.0, 46.0)]);
}

#[test]
fn a_text_with_only_a_note_takes_no_space() {
    let list = paint(&format!(
        r#"{},{{"t":"text","text":"Next"}}"#,
        text("mt-[30pt]", &note("n"))
    ));
    let page = &list.pages[0];
    assert_eq!(page.notes.len(), 1);
    assert!(
        (glyphs(&list)[0].3 - 43.66).abs() < 0.1,
        "{:?} {:?}",
        glyphs(&list),
        notes_of(page)
    );
}

#[test]
fn a_note_needs_a_text_and_an_opaque_color() {
    let message = |note: &str| {
        let json = document("", &format!(r#"{{"t":"view","notes":[{note}]}}"#));
        try_lay_out(&json, &Limits::default())
            .err()
            .expect("an error")
            .to_string()
    };
    for (note, expected) in [
        (r#"{"text":" \n "}"#, "text"),
        (r##"{"text":"a","color":"#ff000080"}"##, "color"),
        (r#"{"text":"a","color":"reddish"}"#, "color"),
        (r#"{"text":"a","date":"yesterday"}"#, "date"),
    ] {
        let message = message(note);
        assert!(message.contains(expected), "{message}");
        assert!(message.contains("notes[0]"), "{message}");
    }
}
