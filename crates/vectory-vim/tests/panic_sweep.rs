//! A deterministic never-panic sweep through the transformers.
//!
//! Every fixture is mutated with a fixed-seed generator and pushed through the
//! whole pipeline: parse, convert to a drawing, emit SVG, and read it back. The
//! sweep asserts nothing about the answers, only that they arrive.

mod common;

use std::panic::catch_unwind;

/// How many mutations each fixture gets.
const ITERATIONS: usize = 250;

/// A linear congruential generator, so the sweep is reproducible.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 32) as u32
    }

    fn below(&mut self, bound: usize) -> usize {
        if bound == 0 {
            0
        } else {
            self.next_u32() as usize % bound
        }
    }
}

/// Bytes chosen to hit the grammar's interesting characters.
const ALPHABET: &[u8] = b"MLHVCSQTAZmlhvcsqtaz0189.,-+eE \t\n\r%()#<>/=\"'x:uurlg";

fn mutate(rng: &mut Rng, bytes: &mut Vec<u8>) {
    if bytes.is_empty() {
        bytes.push(ALPHABET[rng.below(ALPHABET.len())]);
        return;
    }
    match rng.below(5) {
        0 => {
            let index = rng.below(bytes.len());
            bytes[index] = ALPHABET[rng.below(ALPHABET.len())];
        }
        1 => {
            let index = rng.below(bytes.len() + 1);
            bytes.insert(index, ALPHABET[rng.below(ALPHABET.len())]);
        }
        2 => {
            let index = rng.below(bytes.len());
            bytes.remove(index);
        }
        3 => {
            let length = rng.below(bytes.len());
            bytes.truncate(length);
        }
        _ => {
            let first = rng.below(bytes.len());
            let second = rng.below(bytes.len());
            bytes.swap(first, second);
        }
    }
}

/// Runs one input through the whole pipeline, returning `Err` on a panic.
fn survives(input: &str) -> Result<(), String> {
    catch_unwind(|| {
        if let Ok(document) = vectory_svg::SvgDocument::parse(input) {
            if let Ok((drawing, _)) = vectory_vim::from_svg(&document) {
                let emitted = vectory_vim::to_svg(&drawing);
                if let Ok(reparsed) = vectory_svg::SvgDocument::parse(&emitted.to_string()) {
                    // A drawing that survives a round trip must be stable.
                    if let Ok((second, _)) = vectory_vim::from_svg(&reparsed) {
                        assert_eq!(second, drawing, "the round trip is not stable");
                    }
                }
            }
        }
    })
    .map_err(|_| format!("the pipeline panicked on {input:?}"))
}

#[test]
fn mutated_documents_never_panic() {
    let mut failures = Vec::new();
    let mut converted = 0;
    for (name, fixture) in common::FIXTURES {
        let mut rng = Rng::new(0x5851_f42d_4c95_7f2d ^ name.len() as u64);
        for _ in 0..ITERATIONS {
            let mut bytes = fixture.as_bytes().to_vec();
            for _ in 0..(1 + rng.below(4)) {
                mutate(&mut rng, &mut bytes);
            }
            let input = String::from_utf8_lossy(&bytes).into_owned();
            if let Err(failure) = survives(&input) {
                failures.push(failure);
            }
            if let Ok(document) = vectory_svg::SvgDocument::parse(&input) {
                if vectory_vim::from_svg(&document).is_ok() {
                    converted += 1;
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} inputs panicked; the first is {}",
        failures.len(),
        failures[0]
    );
    assert!(converted > 50, "only {converted} mutated inputs converted");
}

#[test]
fn hand_built_drawings_serialize_without_panicking() {
    let mut drawing = vectory_vim::Drawing::new(f64::INFINITY, f64::NAN);
    drawing.view_box = Some(vectory_svg::ViewBox {
        min_x: f64::NEG_INFINITY,
        min_y: 0.0,
        width: f64::NAN,
        height: -1.0,
    });
    drawing.shapes.push(vectory_vim::Shape::new(
        vectory_vim::Geometry::Path(vec![
            vectory_svg::PathCommand::MoveTo(vectory_svg::Point::new(f64::NAN, f64::INFINITY)),
            vectory_svg::PathCommand::ArcTo {
                rx: f64::NAN,
                ry: f64::INFINITY,
                x_axis_rotation: f64::NEG_INFINITY,
                large_arc: true,
                sweep: false,
                end: vectory_svg::Point::new(0.0, -0.0),
            },
            vectory_svg::PathCommand::Close,
        ]),
        vectory_vim::Style::default(),
    ));
    drawing.shapes.push(vectory_vim::Shape::new(
        vectory_vim::Geometry::Circle {
            cx: f64::NAN,
            cy: 0.0,
            r: f64::NEG_INFINITY,
        },
        vectory_vim::Style::default(),
    ));
    let mut degenerate = vectory_vim::Shape::new(
        vectory_vim::Geometry::Rect {
            x: 0.0,
            y: 0.0,
            width: -1.0,
            height: f64::NAN,
            rx: f64::INFINITY,
            ry: -1.0,
        },
        vectory_vim::Style::default(),
    );
    degenerate.transform = vectory_svg::Transform::new(
        f64::NAN,
        f64::INFINITY,
        0.0,
        f64::NAN,
        f64::NEG_INFINITY,
        0.0,
    );
    drawing.shapes.push(degenerate);
    let result = catch_unwind(|| vectory_vim::to_svg(&drawing).to_string());
    let text = result.expect("serializing a degenerate drawing panicked");
    assert!(!text.is_empty());
    // A viewBox with a negative height is not something SVG can express, so
    // that document is not readable; the shapes on their own are, because
    // non-finite coordinates are written as zero.
    let mut shapes_only = vectory_vim::Drawing::new(10.0, 10.0);
    shapes_only.shapes = drawing.shapes.clone();
    let text = vectory_vim::to_svg_string(&shapes_only);
    vectory_svg::SvgDocument::parse(&text).expect("the emitted shapes should parse");
    assert!(text.contains("d=\"M 0 0 A 0 0 0 1 0 0 0 Z\""), "{text}");
    // Every geometry kind converts to a path without panicking.
    for geometry in [
        vectory_vim::Geometry::Polyline(vec![]),
        vectory_vim::Geometry::Polygon(vec![vectory_svg::Point::new(0.0, 0.0)]),
        vectory_vim::Geometry::Group(vec![]),
    ] {
        let transformed =
            catch_unwind(|| geometry.transformed(vectory_svg::Transform::rotate(f64::NAN)));
        assert!(transformed.is_ok(), "{geometry:?} panicked");
    }
}

#[test]
fn a_degenerate_transform_is_handled() {
    // A singular transform has no inverse, and the conversion still works.
    let document = vectory_svg::SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <rect width="5" height="5" transform="scale(0)"/>
  <circle cx="1" cy="1" r="1" transform="matrix(0,0,0,0,0,0)"/>
  <path d="M0 0 A5 5 0 1 1 10 10" transform="scale(0,1)"/>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, losses) = vectory_vim::from_svg(&document).expect("document converts");
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(drawing.shapes.len(), 3);
    assert!(vectory_svg::Transform::scale(0.0, 0.0).invert().is_none());
}
