//! Exercises transform parsing and canonical formatting independently of paths.

#![no_main]

use libfuzzer_sys::fuzz_target;
use vectory_svg::transform::{format_transform_ops, parse_transform_list};

fuzz_target!(|data: &str| {
    match parse_transform_list(data) {
        Ok(ops) => {
            let formatted = format_transform_ops(&ops);
            let reparsed =
                parse_transform_list(&formatted).expect("canonical transform list must parse");
            assert_eq!(reparsed, ops, "transform list is not stable");
        }
        Err(error) => assert!(error.offset <= data.len()),
    }
});
