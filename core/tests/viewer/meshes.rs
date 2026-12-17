//! Shadings of triangles and patches, with colors and with functions, and the functions of
//! shadings, compared with hayro's rasterization.

use crate::paint::{assert_matches, binary, page};

const RAINBOW: &str = "<< /FunctionType 3 /Domain [0 1] /Bounds [0.4 0.7] /Encode [0 1 1 0 0 1] /Functions [<< /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [1 1 0] /N 1 >> << /FunctionType 2 /Domain [0 1] /C0 [0 1 1] /C1 [0 0.6 0] /N 2 >> << /FunctionType 2 /Domain [0 1] /C0 [0 1 1] /C1 [0.2 0 0.8] /N 1 >>] >>";

/// Mesh data with flags of 8 bits, coordinates of 16 bits from 0 to 100 and colors of 8 bits.
#[derive(Default)]
struct Mesh(Vec<u8>);

impl Mesh {
    fn flag(&mut self, flag: u8) -> &mut Self {
        self.0.push(flag);
        self
    }

    fn points(&mut self, points: &[(f64, f64)]) -> &mut Self {
        for (x, y) in points {
            for value in [x, y] {
                let coded = (value / 100.0 * 65535.0).round() as u16;
                self.0.extend_from_slice(&coded.to_be_bytes());
            }
        }
        self
    }

    fn color(&mut self, color: &[u8]) -> &mut Self {
        self.0.extend_from_slice(color);
        self
    }
}

const RED: &[u8] = &[230, 20, 20];
const GREEN: &[u8] = &[10, 200, 40];
const BLUE: &[u8] = &[20, 30, 240];
const YELLOW: &[u8] = &[250, 230, 10];

/// Builds the data of a mesh with the given encoding of its colors.
type MeshData<'a> = &'a dyn Fn(&dyn Fn(&[u8]) -> Vec<u8>) -> Vec<u8>;

/// Compare a mesh as a pattern and with the `sh` operator. The colors are RGB, or the
/// parameter of a function in their first component.
#[track_caller]
fn assert_mesh_matches(kind: u8, extra: &str, mesh: MeshData<'_>) {
    for function in [None, Some(RAINBOW)] {
        let (data, decode, function) = match function {
            None => (mesh(&<[u8]>::to_vec), "0 1 0 1 0 1", String::new()),
            Some(function) => (
                mesh(&|color| vec![color[0]]),
                "0 1",
                format!("/Function {function}"),
            ),
        };
        let flag = if kind == 5 { "" } else { "/BitsPerFlag 8" };
        let shading = binary(
            &format!(
                "/ShadingType {kind} /ColorSpace /DeviceRGB /BitsPerCoordinate 16 /BitsPerComponent 8 {flag} /Decode [0 100 0 100 {decode}] {function} {extra}"
            ),
            &data,
        );
        let pattern = "<< /Type /Pattern /PatternType 2 /Shading 5 0 R >>";
        for (resources, content) in [
            (
                "/Pattern << /P 6 0 R >>",
                "/Pattern cs /P scn 5 5 90 90 re f",
            ),
            ("/Shading << /S 5 0 R >>", "/S sh"),
        ] {
            assert_matches(
                &page(resources, content, &[&shading, pattern]),
                2.0,
                12,
                3.0,
            );
        }
    }
}

// Each vertex after the first triangle shares an edge of the triangle before it.
#[test]
fn free_form_triangles_match() {
    assert_mesh_matches(4, "", &|color| {
        let mut mesh = Mesh::default();
        mesh.flag(0).points(&[(10.0, 10.0)]).color(&color(RED));
        mesh.flag(0).points(&[(45.0, 85.0)]).color(&color(GREEN));
        mesh.flag(0).points(&[(50.0, 15.0)]).color(&color(BLUE));
        mesh.flag(1).points(&[(90.0, 80.0)]).color(&color(YELLOW));
        mesh.flag(2).points(&[(92.0, 30.0)]).color(&color(RED));
        mesh.0
    });
}

#[test]
fn lattices_of_triangles_match() {
    assert_mesh_matches(5, "/VerticesPerRow 3", &|color| {
        let mut mesh = Mesh::default();
        let colors = [RED, GREEN, BLUE, YELLOW, BLUE, RED, GREEN, YELLOW, RED];
        for (index, vertex) in colors.into_iter().enumerate() {
            let (column, row) = ((index % 3) as f64, (index / 3) as f64);
            let point = (
                column * 38.0 + 8.0 + row * 4.0,
                row * 36.0 + 10.0 + column * 5.0,
            );
            mesh.points(&[point]).color(&color(vertex));
        }
        mesh.0
    });
}

/// The twelve border points of a patch from its lower left corner up and around, with
/// borders that bend by `bend`.
fn border((left, bottom): (f64, f64), size: f64, bend: f64) -> Vec<(f64, f64)> {
    let (right, top) = (left + size, bottom + size);
    let (near, far) = (size / 3.0, size * 2.0 / 3.0);
    vec![
        (left, bottom),
        (left - bend, bottom + near),
        (left + bend, bottom + far),
        (left, top),
        (left + near, top + bend),
        (left + far, top - bend),
        (right, top),
        (right + bend, top - near),
        (right - bend, top - far),
        (right, bottom),
        (right - near, bottom - bend),
        (right - far, bottom + bend),
    ]
}

/// A patch and three that continue it at each of its other edges in turn.
fn patches(kind: u8, color: &dyn Fn(&[u8]) -> Vec<u8>) -> Vec<u8> {
    let inner = |(left, bottom): (f64, f64), size: f64| {
        let (near, far) = (size * 0.4, size * 0.7);
        vec![
            (left + near, bottom + near),
            (left + near, bottom + far),
            (left + far, bottom + far),
            (left + far, bottom + near),
        ]
    };
    let mut mesh = Mesh::default();
    mesh.flag(0).points(&border((12.0, 12.0), 36.0, 5.0));
    if kind == 7 {
        mesh.points(&inner((12.0, 12.0), 36.0));
    }
    for corner in [RED, GREEN, BLUE, YELLOW] {
        mesh.color(&color(corner));
    }
    // Above the first patch, then to the right of that one and below the third.
    let next = [
        (
            1,
            [
                (50.0, 60.0),
                (46.0, 75.0),
                (49.0, 88.0),
                (35.0, 90.0),
                (25.0, 86.0),
                (12.0, 89.0),
                (10.0, 75.0),
                (14.0, 60.0),
            ],
        ),
        (
            3,
            [
                (60.0, 50.0),
                (75.0, 46.0),
                (88.0, 49.0),
                (90.0, 60.0),
                (86.0, 75.0),
                (89.0, 88.0),
                (75.0, 90.0),
                (62.0, 86.0),
            ],
        ),
        (
            2,
            [
                (60.0, 20.0),
                (72.0, 8.0),
                (90.0, 10.0),
                (94.0, 20.0),
                (90.0, 30.0),
                (93.0, 40.0),
                (80.0, 42.0),
                (70.0, 44.0),
            ],
        ),
    ];
    for (flag, points) in next {
        mesh.flag(flag).points(&points);
        if kind == 7 {
            mesh.points(&inner(points[4], -20.0));
        }
        mesh.color(&color(YELLOW)).color(&color(RED));
    }
    mesh.0
}

#[test]
fn coons_patches_match() {
    assert_mesh_matches(6, "", &|color| patches(6, color));
}

#[test]
fn tensor_product_patches_match() {
    assert_mesh_matches(7, "", &|color| patches(7, color));
}

#[test]
fn shadings_with_bounds_and_background_match() {
    let functions = "[<< /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >> << /FunctionType 2 /Domain [0 1] /C0 [1] /C1 [0.2] /N 3 >> << /FunctionType 3 /Domain [0 1] /Bounds [0.5] /Encode [0 1 0 1] /Functions [<< /FunctionType 2 /Domain [0 1] /C0 [0.1] /C1 [0.9] /N 1 >> << /FunctionType 2 /Domain [0 1] /C0 [0.9] /C1 [0.3] /N 1 >>] >>]";
    for (kind, coords) in [(2, "20 20 80 70"), (3, "40 40 5 60 55 35")] {
        for extend in ["false false", "true true"] {
            let shading = format!(
                "/ShadingType {kind} /ColorSpace /DeviceRGB /Coords [{coords}] /Function {functions} /Extend [{extend}] /BBox [10 15 85 90] /Background [0.8 0.9 1]"
            );
            let pattern = format!("<< /Type /Pattern /PatternType 2 /Shading << {shading} >> >>");
            let pdf = page(
                "/Pattern << /P 5 0 R >>",
                "/Pattern cs /P scn 5 5 90 90 re f",
                &[&pattern],
            );
            assert_matches(&pdf, 2.0, 4, 2.0);
            let pdf = page(&format!("/Shading << /S << {shading} >> >>"), "/S sh", &[]);
            assert_matches(&pdf, 2.0, 4, 2.0);
        }
    }
}
