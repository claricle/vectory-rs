//! Exercises the public converter, including geometry normalization.

#![no_main]

use libfuzzer_sys::fuzz_target;
use vectory_vim::{Geometry, Shape};

fn assert_paths(shapes: &[Shape]) {
    for shape in shapes {
        match &shape.geometry {
            Geometry::Group(children) => assert_paths(children),
            Geometry::Path(_) => {}
            _ => panic!("svg_to_vim must normalize non-group geometry to paths"),
        }
    }
}

fuzz_target!(|data: &str| {
    if let Ok(document) = vectory_svg::SvgDocument::parse(data) {
        if let Ok((drawing, _losses)) = vectory::svg_to_vim(&document) {
            assert_paths(&drawing.shapes);
        }
    }
});
