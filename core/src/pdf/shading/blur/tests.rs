use super::{MAX_VERTICES, Mesh, VERTEX_BYTES, VERTEX_LIMIT, has_large_corners, lines};
use crate::deflate::inflate_zlib;
use crate::shadow::BlurredBox;

fn mesh(size: (f32, f32), radius: f32, deviation: f32) -> Mesh {
    Mesh {
        shape: BlurredBox {
            width: size.0,
            height: size.1,
            radii: [(radius, radius); 4],
            deviation,
        },
        inverse: false,
    }
}

#[test]
fn lines_are_close_to_each_other_where_the_blur_is() {
    // From 6 outside to 11 inside, and the same on the other side.
    let lines = lines(100.0, 5.0, 5.0, 2.0, 0.6);
    assert_eq!((lines[0], lines[lines.len() - 1]), (-6.0, 106.0));
    let widest = lines
        .windows(2)
        .map(|pair| (pair[0], pair[1]))
        .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
    assert_eq!(widest, Some((11.0, 89.0)));
    assert!(
        lines
            .windows(2)
            .all(|pair| pair[0] < pair[1] && (pair[1] - pair[0] <= 1.21 || pair[0] == 11.0))
    );
}

#[test]
fn lines_go_through_a_box_that_is_small_compared_to_the_blur() {
    let lines = lines(10.0, 2.0, 2.0, 5.0, 0.6);
    assert_eq!((lines[0], lines[lines.len() - 1]), (-15.0, 25.0));
    assert!(lines.windows(2).all(|pair| pair[1] - pair[0] <= 3.0));
}

#[test]
fn a_mesh_has_a_limit() {
    // Tiny and huge compared to the blur, with corners that need a mesh.
    let mut uneven = mesh((14_400.0, 14_400.0), 7_200.0, 0.05);
    uneven.shape.radii[1] = (0.0, 0.0);
    for mesh in [mesh((10.0, 10.0), 0.0, 1_000.0), uneven] {
        let (columns, rows) = mesh.lines();
        assert!(columns.len() > 1 && rows.len() > 1);
        assert!(columns.len() * rows.len() <= VERTEX_LIMIT);
        assert!(!has_large_corners(&mesh.shape));
    }
}

#[test]
fn shapes_stand_in_for_the_mesh_of_large_corners() {
    let card = mesh((200.0, 100.0), 8.0, 2.0);
    assert!(card.vertices() <= MAX_VERTICES);
    let circle = mesh((200.0, 200.0), 100.0, 1.0);
    assert!(circle.vertices() > MAX_VERTICES);
    assert!(has_large_corners(&circle.shape));
}

#[test]
fn a_mesh_starts_and_ends_without_a_shadow() {
    // Firefox shows the last column at the first one.
    for inverse in [false, true] {
        let mesh = Mesh {
            inverse,
            ..mesh((40.0, 20.0), 4.0, 2.0)
        };
        let (columns, rows) = mesh.lines();
        let mut data = Vec::new();
        let encoded = mesh.encode(&columns, &rows);
        let result = inflate_zlib(&encoded, |bytes| {
            data.extend_from_slice(bytes);
            Ok::<_, ()>(())
        });
        assert!(result.is_ok());
        let row_bytes = columns.len() * VERTEX_BYTES;
        let mut row = vec![0_u8; row_bytes];
        let mut strongest = 0;
        for (index, filtered) in data.chunks_exact(row_bytes + 1).enumerate() {
            assert_eq!(filtered[0], 2);
            for (byte, difference) in row.iter_mut().zip(&filtered[1..]) {
                *byte = byte.wrapping_add(*difference);
            }
            let outside = if inverse { 255 } else { 0 };
            let values: Vec<u8> = row
                .as_chunks::<VERTEX_BYTES>()
                .0
                .iter()
                .map(|vertex| vertex[4].abs_diff(outside))
                .collect();
            assert_eq!((values[0], values[values.len() - 1]), (0, 0));
            if index == 0 || index == rows.len() - 1 {
                assert!(values.iter().all(|value| *value == 0));
            }
            strongest = strongest.max(values.into_iter().max().unwrap_or(0));
        }
        assert_eq!(strongest, 255);
    }
}
