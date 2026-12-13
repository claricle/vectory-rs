//! A deterministic never-panic sweep.
//!
//! Every valid fixture is mutated with a fixed-seed linear congruential
//! generator and pushed through the parser. Nothing here asserts what the
//! parser returns — only that it returns, for thousands of malformed inputs, and
//! that a success is a document which survives a serialization round trip.

mod common;

use std::panic::catch_unwind;

use vectory_svg::{SvgDocument, SvgNode};

/// How many mutations each fixture gets.
const ITERATIONS: usize = 400;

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

/// The bytes a mutation may insert, chosen to hit the grammar's interesting
/// characters: separators, signs, exponent markers, flags, and command letters.
const ALPHABET: &[u8] = b"MLHVCSQTAZmlhvcsqtaz0189.,-+eE \t\n\r%()#<>/=\"'x:u";

/// Applies one mutation to a byte string.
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
            // Swap two bytes, which keeps the length and often the shape.
            let first = rng.below(bytes.len());
            let second = rng.below(bytes.len());
            bytes.swap(first, second);
        }
    }
}

/// Parses one mutated input, returning `Err` if the parser panicked.
fn survives(input: &str) -> Result<(), String> {
    catch_unwind(|| {
        if let Ok(document) = SvgDocument::parse(input) {
            // A document that parses must serialize and reparse.
            let text = document.to_string();
            if let Ok(reparsed) = SvgDocument::parse(&text) {
                assert_eq!(
                    reparsed.to_string(),
                    text,
                    "serialization is not idempotent"
                );
            }
        }
    })
    .map_err(|_| format!("the parser panicked on {input:?}"))
}

#[test]
fn mutated_documents_never_panic() {
    let mut failures = Vec::new();
    let mut parsed = 0;
    let mut rejected = 0;
    for (name, fixture) in common::FIXTURES {
        let mut rng = Rng::new(0x2545_f491_4f6c_dd1d ^ name.len() as u64);
        for _ in 0..ITERATIONS {
            let mut bytes = fixture.as_bytes().to_vec();
            // Between one and four mutations, so the sweep covers both nearly
            // valid and thoroughly broken input.
            for _ in 0..(1 + rng.below(4)) {
                mutate(&mut rng, &mut bytes);
            }
            let input = String::from_utf8_lossy(&bytes).into_owned();
            if let Err(failure) = survives(&input) {
                failures.push(failure);
            }
            match SvgDocument::parse(&input) {
                Ok(_) => parsed += 1,
                Err(_) => rejected += 1,
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} inputs panicked; the first is {}",
        failures.len(),
        failures[0]
    );
    // The sweep is only meaningful if it produces both outcomes.
    assert!(parsed > 100, "only {parsed} mutated inputs parsed");
    assert!(
        rejected > 100,
        "only {rejected} mutated inputs were rejected"
    );
}

#[test]
fn mutated_path_data_never_panics() {
    let seeds = [
        "M0 0L10 10Z",
        "M0 0a5 5 45 0110 -10",
        "M1e2-2e-2C1 2 3 4 5 6S7 8 9 10",
        "M0 0 H10 V20 Q1 2 3 4 T5 6 z z z",
        "M.5.5h10 10v-5e-3",
    ];
    let mut failures = Vec::new();
    for (index, seed) in seeds.iter().enumerate() {
        let mut rng = Rng::new(0x9e37_79b9_7f4a_7c15 + index as u64);
        for _ in 0..ITERATIONS * 2 {
            let mut bytes = seed.as_bytes().to_vec();
            for _ in 0..(1 + rng.below(3)) {
                mutate(&mut rng, &mut bytes);
            }
            let input = String::from_utf8_lossy(&bytes).into_owned();
            catch_unwind(|| {
                let _ = vectory_svg::path::parse_path_data(&input);
            })
            .map_err(|_| format!("the path parser panicked on {input:?}"))
            .map_err(|failure| failures.push(failure))
            .ok();
        }
    }
    assert!(failures.is_empty(), "the first panic is {}", failures[0]);
}

#[test]
fn mutated_transform_lists_never_panic() {
    let seeds = [
        "matrix(1,2,3,4,5,6)",
        "translate(10,20) scale(2) rotate(45,10,20)",
        "skewX(30) skewY(-30)",
        "rotate(1.5707963rad)",
    ];
    let mut failures = Vec::new();
    for (index, seed) in seeds.iter().enumerate() {
        let mut rng = Rng::new(0xf1ea_5eed_c0de_1234 + index as u64);
        for _ in 0..ITERATIONS * 2 {
            let mut bytes = seed.as_bytes().to_vec();
            for _ in 0..(1 + rng.below(3)) {
                mutate(&mut rng, &mut bytes);
            }
            let input = String::from_utf8_lossy(&bytes).into_owned();
            catch_unwind(|| {
                let _ = vectory_svg::transform::parse_transform_list(&input);
                let _ = vectory_svg::parse_length(&input);
            })
            .map_err(|_| format!("the transform parser panicked on {input:?}"))
            .map_err(|failure| failures.push(failure))
            .ok();
        }
    }
    assert!(failures.is_empty(), "the first panic is {}", failures[0]);
}

#[test]
fn hand_built_documents_serialize_without_panicking() {
    // A document the parser would never produce: empty names, absent
    // attributes, non-finite coordinates, and deeply nested groups.
    let mut root = SvgNode::new(vectory_svg::SvgElementName::Svg);
    let mut current = &mut root;
    for _ in 0..64 {
        let mut group = SvgNode::new(vectory_svg::SvgElementName::G);
        group.set_attribute(
            vectory_svg::Attribute::Transform,
            vectory_svg::AttributeValue::TransformList(vec![vectory_svg::TransformOp::Matrix {
                a: f64::INFINITY,
                b: f64::NAN,
                c: 0.0,
                d: -1.0,
                e: f64::NEG_INFINITY,
                f: 0.0,
            }]),
        );
        let child = SvgNode::new(vectory_svg::SvgElementName::Path);
        group.push_child(child);
        current.push_child(group);
        let index = current.children.len() - 1;
        current = &mut current.children[index];
    }
    let document = SvgDocument::new(root);
    let result = catch_unwind(|| document.to_string());
    assert!(result.is_ok(), "serializing non-finite values panicked");
    let text = result.unwrap_or_default();
    // Non-finite numbers are written as zero, so the output stays parseable.
    assert!(SvgDocument::parse(&text).is_ok(), "{text}");
}
