use super::*;

/// Answers with one glyph per character, or not at all.
struct Fake;

impl Shape for Fake {
    fn shape(&mut self, fonts: &FontFiles, request: &Request) -> Result<Vec<Line>, Error> {
        assert_eq!((fonts.supplied, fonts.files.len()), (1, 2));
        assert_eq!(fonts.files[1].as_ref(), b"two");
        let glyphs = request.text.char_indices().map(|(start, c)| Glyph {
            id: c as u16,
            x: start as f32 * 0.5,
            y: -0.25,
            text: start..start + c.len_utf8(),
        });
        match request.text.as_str() {
            "?" => Err(Error::MissingFormGlyph),
            "!" => Err(Error::Limit),
            text => Ok(vec![Line {
                text: text.to_owned(),
                runs: vec![Run {
                    face: Face {
                        file: 1,
                        coordinates: vec![(Tag::new(b"wght"), 450.5)],
                    },
                    x: request.width,
                    glyphs: glyphs.collect(),
                }],
            }]),
        }
    }
}

fn request(text: &str) -> Request {
    Request {
        text: text.to_owned(),
        width: 120.5,
        size: 12.0,
        line_height: 14.4,
        multiline: true,
        align: Align::Center,
    }
}

fn fonts() -> FontFiles {
    FontFiles {
        files: vec![b"one".to_vec().into(), b"two".to_vec().into()],
        supplied: 1,
    }
}

#[test]
fn answers_reach_the_values_in_their_order() -> Result<(), Error> {
    let texts = ["سلام", "?", "Zoë"];
    let mut relay = Relay::default();
    for text in texts {
        assert_eq!(relay.shape(&fonts(), &request(text)), Ok(Vec::new()));
    }
    let answers = answer(&relay.into_requests(), &mut Fake)?;
    let mut relay = Relay::with_answers(&answers)?;
    for text in texts {
        assert_eq!(
            relay.shape(&fonts(), &request(text)),
            Fake.shape(&fonts(), &request(text))
        );
    }
    assert!(relay.into_requests().is_empty());
    Ok(())
}

#[test]
fn errors_and_damaged_input_end_the_exchange() {
    let mut relay = Relay::default();
    let _ = relay.shape(&fonts(), &request("!"));
    let requests = relay.into_requests();
    assert_eq!(answer(&requests, &mut Fake), Err(Error::Limit));
    // The fonts alone are a valid list without requests.
    let fonts_end = 2 * 4 + 2 * (4 + 3);
    for end in (0..requests.len()).filter(|end| *end != fonts_end) {
        assert!(answer(&requests[..end], &mut Fake).is_err(), "{end}");
    }
    for bytes in [&[2_u8, 0, 0][..], &[255; 4], &[2, 0, 0, 0, 9, 0, 0, 0]] {
        assert!(Relay::with_answers(bytes).is_err());
    }
}
