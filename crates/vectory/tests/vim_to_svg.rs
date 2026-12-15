//! Canonical bytes and drawing equality through the public conversion API.

#[path = "../../vectory-vim/tests/common/mod.rs"]
mod common;

use vectory::svg::{serialize::serialize, SvgDocument};
use vectory::vim::Drawing;
use vectory::{svg_to_vim, to_svg_string, vim_to_svg};

fn drawing(name: &str) -> Drawing {
    let source = SvgDocument::parse(common::fixture(name)).expect("fixture parses");
    svg_to_vim(&source).expect("fixture converts").0
}

#[test]
fn canonical_presentation() {
    let output = to_svg_string(&drawing("presentation"));
    let directory =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/canonical");
    let golden = directory.join("presentation.svg");
    if std::env::var("UPDATE_CANONICAL_SVG").as_deref() == Ok("1") {
        std::fs::create_dir_all(directory).expect("create golden directory");
        std::fs::write(&golden, &output).expect("write canonical SVG");
    }
    assert_eq!(
        output,
        std::fs::read_to_string(golden).expect("read golden")
    );
}

#[test]
fn canonical_bytes_and_drawings_survive_round_trips() {
    for &name in common::CONVERTIBLE {
        let original = drawing(name);
        let output = to_svg_string(&original);
        assert_eq!(serialize(&vim_to_svg(&original)), output, "{name}");
        let parsed = SvgDocument::parse(&output).expect("canonical SVG parses");
        assert_eq!(serialize(&parsed), output, "{name}");
        let (round_trip, _) = svg_to_vim(&parsed).expect("canonical SVG converts");
        assert_eq!(round_trip, original, "{name}");
    }
}
