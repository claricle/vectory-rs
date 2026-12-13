//! Fuzzes the `d` attribute grammar and the transform list grammar.
//!
//! Both parsers promise to return rather than panic, and to report an error with
//! a byte offset that lies inside the input. Whatever they accept must also
//! survive a formatting round trip, since the canonical form is what the
//! serializer writes.

#![no_main]

use libfuzzer_sys::fuzz_target;
use vectory_svg::path::{format_path_commands, parse_path_data};
use vectory_svg::transform::{format_transform_ops, parse_transform_list};

fuzz_target!(|data: &str| {
    if let Ok(commands) = parse_path_data(data) {
        let formatted = format_path_commands(&commands);
        let reparsed = parse_path_data(&formatted)
            .unwrap_or_else(|error| panic!("canonical path data does not parse: {error}"));
        assert_eq!(reparsed, commands, "path data is not stable");
    } else if let Err(error) = parse_path_data(data) {
        assert!(
            error.offset <= data.len(),
            "path error offset {} is outside {} bytes",
            error.offset,
            data.len()
        );
    }

    if let Ok(ops) = parse_transform_list(data) {
        let formatted = format_transform_ops(&ops);
        let reparsed = parse_transform_list(&formatted)
            .unwrap_or_else(|error| panic!("canonical transform list does not parse: {error}"));
        assert_eq!(reparsed, ops, "transform list is not stable");
    } else if let Err(error) = parse_transform_list(data) {
        assert!(
            error.offset <= data.len(),
            "transform error offset {} is outside {} bytes",
            error.offset,
            data.len()
        );
    }
});
