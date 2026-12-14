//! Conformance against the shared corpus when the vectory-testsuite
//! checkout is present: every fixture parses without panicking, and the
//! results match the vectory-rs oracle manifest.

use std::fs;
use std::path::{Path, PathBuf};

fn suite_dir() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("VECTORY_TESTSUITE") {
        return Some(PathBuf::from(path));
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find_map(|dir| {
            let candidate = dir.join("vectory-testsuite");
            (candidate
                .join("expectations")
                .join("manifest.json")
                .exists())
            .then_some(candidate)
        })
}

#[test]
fn the_shared_corpus_matches_the_vectory_r_oracle() {
    let Some(suite) = suite_dir() else {
        eprintln!("skipping: no vectory-testsuite checkout next to this repo");
        return;
    };
    let manifest: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(suite.join("expectations").join("manifest.json"))
            .expect("manifest is readable"),
    )
    .expect("manifest is valid JSON");

    let mut checked = 0;
    for fixture in
        fs::read_dir(suite.join("corpus").join("svg")).expect("corpus directory is readable")
    {
        let path = fixture.expect("fixture is readable").path();
        let relative = format!(
            "svg/{}",
            path.file_name().expect("fixture name").to_string_lossy()
        );
        let Some(entry) = manifest["fixtures"].get(&relative) else {
            panic!("{relative}: missing from the manifest");
        };
        let bytes = fs::read(&path).expect("fixture is readable");
        let text = String::from_utf8(bytes).expect("svg fixtures are utf-8");
        let result = vectory_svg::parse::parse(&text);
        checked += 1;

        let parsed = entry["parsed"].as_bool().expect("manifest parsed flag");
        match (parsed, result) {
            (false, Err(_)) => {}
            (false, Ok(_)) => {
                panic!("{relative}: the oracle rejects this input; vectory-rs accepted it")
            }
            (true, Err(error)) => {
                panic!("{relative}: the oracle reads this file; vectory-rs failed with {error}")
            }
            (true, Ok(_)) => {}
        }
    }
    assert!(
        checked >= 10,
        "the corpus unexpectedly shrank: only {checked} fixtures"
    );
}
