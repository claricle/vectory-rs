//! Fuzzes reading a document, serializing it, and reading it back.
//!
//! The invariant under attack is that serialization is idempotent: whatever the
//! parser accepts must serialize to text that parses to an equal document, and
//! must convert to a drawing that converts to the same drawing again. The target
//! takes `&str`, so libFuzzer supplies valid UTF-8 and the XML parser is reached
//! rather than a decoding error.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &str| {
    let Ok(document) = vectory_svg::SvgDocument::parse(data) else {
        return;
    };
    let once = document.to_string();
    let Ok(reparsed) = vectory_svg::SvgDocument::parse(&once) else {
        panic!("serialized output does not parse: {once}");
    };
    assert_eq!(reparsed, document, "the model changed across a round trip");
    assert_eq!(reparsed.to_string(), once, "serialization is not idempotent");

    let Ok((drawing, _)) = vectory_vim::from_svg(&document) else {
        return;
    };
    let emitted = vectory_vim::to_svg(&drawing);
    let Ok(reparsed) = vectory_svg::SvgDocument::parse(&emitted.to_string()) else {
        panic!("emitted drawing does not parse: {emitted}");
    };
    let Ok((second, _)) = vectory_vim::from_svg(&reparsed) else {
        return;
    };
    assert_eq!(second, drawing, "the drawing changed across a round trip");
});
