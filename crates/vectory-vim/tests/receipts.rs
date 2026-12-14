//! The receipt is a document the public receipts page is built from, so it is
//! tested as one: it must be valid JSON, its shape must be the shape its schema
//! number promises, and every count in it must equal what the code it describes
//! reports when asked directly.

use std::fs;
use std::path::{Path, PathBuf};

use vectory_svg::coverage::{
    GEOMETRY_ATTRIBUTES, PATH_COMMAND_LETTERS, SHAPE_ELEMENTS, TRANSFORM_FUNCTIONS, TYPED_ELEMENTS,
};
use vectory_vim::capability::{GEOMETRY_KINDS, STYLE_PROPERTIES};
use vectory_vim::color::named_colors;
use vectory_vim::receipts::SCHEMA;

use Json::{Array, Bool, Number, Object, String as Text};

/// The committed fixture corpus.
fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("vectory-svg")
        .join("tests")
        .join("fixtures")
}

/// The fuzz targets the repository carries.
fn fuzz_target_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fuzz")
        .join("fuzz_targets")
}

fn measured() -> String {
    vectory_vim::receipts::document(&corpus_dir(), &fuzz_target_dir())
        .unwrap_or_else(|error| panic!("cannot measure the receipt: {error}"))
        .to_string()
}

fn receipt() -> Json {
    parse(&measured()).unwrap_or_else(|error| panic!("the receipt is not valid JSON: {error}"))
}

#[test]
fn the_receipt_is_valid_json() {
    // A document that parses only up to a point is not JSON, so the reader is
    // required to consume all of it.
    let text = measured();
    assert_eq!(parse(&text), Ok(receipt()));
}

#[test]
fn the_receipt_is_deterministic() {
    // Two measurements of the same code and corpus produce the same bytes, so an
    // artifact can be compared with the one built before it.
    assert_eq!(measured(), measured());
}

#[test]
fn the_receipt_declares_the_schema_it_is_written_for() {
    let receipt = receipt();
    assert_eq!(
        keys(&receipt),
        ["schema", "engine", "version", "coverage", "corpus", "fuzz"]
    );
    assert_eq!(get(&receipt, &["schema"]), Some(&Number(u64::from(SCHEMA))));
    assert_eq!(
        get(&receipt, &["version"]),
        Some(&Text(String::from(env!("CARGO_PKG_VERSION"))))
    );
    assert_eq!(
        keys(coverage_of(&receipt)),
        [
            "path_commands",
            "transform_functions",
            "elements",
            "vector_image_model",
            "colors"
        ]
    );
    assert_eq!(
        keys(corpus_of(&receipt)),
        [
            "files",
            "skipped_non_svg",
            "parsed_ok",
            "rejected_typed_error",
            "serialize_idempotent",
            "vim_converted",
            "vim_round_trip_identical",
            "losses_reported",
            "rejected_by_error",
            "fixtures"
        ]
    );
}

#[test]
fn the_path_grammar_counts_equal_what_the_parser_accepts() {
    let receipt = receipt();
    let section = section_of(&receipt, "path_commands");

    // The crate's own grammar table and the letters the parser accepts are the
    // same letters, measured from both ends.
    assert_eq!(
        count(section, "letters_in_grammar"),
        PATH_COMMAND_LETTERS.len()
    );
    assert_eq!(
        count(section, "letters_accepted"),
        PATH_COMMAND_LETTERS.len(),
        "the parser accepts exactly the letters the table declares"
    );
    let mut declared: Vec<String> = PATH_COMMAND_LETTERS
        .iter()
        .map(|letter| letter.to_string())
        .collect();
    declared.sort();
    assert_eq!(names(section, "accepted"), declared);

    // Every command has an absolute and a relative letter, so the letters fold
    // into half as many commands — and the corpus exercises all of them.
    assert_eq!(
        count(section, "command_kinds"),
        PATH_COMMAND_LETTERS.len() / 2
    );
    assert_eq!(
        count(section, "corpus_command_kinds"),
        count(section, "command_kinds"),
        "the corpus exercises every command the parser builds"
    );
    assert!(count(section, "corpus_commands") > 0);
}

#[test]
fn the_transform_grammar_counts_equal_what_the_parser_accepts() {
    let receipt = receipt();
    let section = section_of(&receipt, "transform_functions");

    assert_eq!(
        count(section, "functions_in_grammar"),
        TRANSFORM_FUNCTIONS.len()
    );
    assert_eq!(
        count(section, "functions_implemented"),
        TRANSFORM_FUNCTIONS.len(),
        "the parser implements every function the table declares"
    );
    assert_eq!(
        names(section, "implemented"),
        TRANSFORM_FUNCTIONS
            .iter()
            .map(|name| String::from(*name))
            .collect::<Vec<_>>()
    );
    // One operation kind per function: the table and the enum agree.
    assert_eq!(count(section, "operation_kinds"), TRANSFORM_FUNCTIONS.len());
    assert!(count(section, "corpus_operation_kinds") > 0);
    assert!(
        count(section, "corpus_operation_kinds") <= count(section, "operation_kinds"),
        "the corpus cannot exercise an operation the parser does not build"
    );
}

#[test]
fn the_element_counts_equal_what_the_tables_report() {
    let receipt = receipt();
    let section = section_of(&receipt, "elements");

    assert_eq!(count(section, "typed"), TYPED_ELEMENTS.len());
    assert_eq!(
        names(section, "typed_names"),
        TYPED_ELEMENTS
            .iter()
            .map(|name| String::from(*name))
            .collect::<Vec<_>>()
    );
    assert_eq!(count(section, "shapes"), SHAPE_ELEMENTS.len());
    assert_eq!(
        count(section, "geometry_attributes"),
        GEOMETRY_ATTRIBUTES.len()
    );
    assert_eq!(
        names(section, "geometry_attribute_names").len(),
        GEOMETRY_ATTRIBUTES.len()
    );
    assert_eq!(
        count(section, "corpus_typed_elements") + untyped_elements(section),
        count(section, "corpus_elements"),
        "every element of the corpus is typed or reported as untyped"
    );
    assert!(count(section, "corpus_shapes") > 0);
}

#[test]
fn the_model_counts_equal_what_the_capability_tables_report() {
    let receipt = receipt();
    let section = section_of(&receipt, "vector_image_model");

    assert_eq!(count(section, "geometry_kinds"), GEOMETRY_KINDS.len());
    assert_eq!(
        names(section, "geometry_kind_names"),
        GEOMETRY_KINDS
            .iter()
            .map(|kind| String::from(*kind))
            .collect::<Vec<_>>()
    );
    assert_eq!(count(section, "style_properties"), STYLE_PROPERTIES.len());
    assert_eq!(
        names(section, "style_property_names").len(),
        STYLE_PROPERTIES.len()
    );

    // Every element the model has an opinion about is fully supported, partly
    // supported, or unsupported, and the three add up to the whole table.
    let full = count(section, "fully_supported");
    let partial = count(section, "partially_supported");
    let unsupported = count(section, "unsupported");
    assert_eq!(
        full + partial + unsupported,
        count(section, "known_elements"),
        "every known element has one support level"
    );
    assert_eq!(names(section, "fully_supported_names").len(), full);
    assert_eq!(names(section, "partially_supported_names").len(), partial);
    assert!(full > 0 && partial > 0 && unsupported > 0);

    // The corpus cannot draw a geometry kind the model does not carry.
    let drawn = names(section, "corpus_geometry_kind_names");
    for kind in &drawn {
        assert!(
            GEOMETRY_KINDS.contains(&kind.as_str()),
            "the corpus draws `{kind}`, which is not a geometry kind"
        );
    }
    assert_eq!(drawn.len(), count(section, "corpus_geometry_kinds"));

    // The losses the conversions reported are all accounted for by kind.
    let by_kind = summed(section, "corpus_losses_by_kind");
    assert_eq!(
        by_kind,
        count(corpus_of(&receipt), "losses_reported"),
        "every reported loss has a kind"
    );
}

#[test]
fn the_color_table_is_counted_and_parses_back() {
    let receipt = receipt();
    let section = section_of(&receipt, "colors");

    assert_eq!(count(section, "named_colors"), named_colors().len());
    assert_eq!(count(section, "distinct_names"), named_colors().len());
    assert_eq!(
        count(section, "names_that_parse_to_the_table_value"),
        named_colors().len(),
        "every name in the table parses to the value the table holds"
    );
}

#[test]
fn the_corpus_counts_add_up() {
    let receipt = receipt();
    let corpus = corpus_of(&receipt);
    let files = count(corpus, "files");
    let parsed = count(corpus, "parsed_ok");
    let rejected = count(corpus, "rejected_typed_error");
    let idempotent = count(corpus, "serialize_idempotent");
    let converted = count(corpus, "vim_converted");
    let identical = count(corpus, "vim_round_trip_identical");

    assert_eq!(files, parsed + rejected, "every file parses or is rejected");
    assert_eq!(
        idempotent, parsed,
        "every parsed fixture serializes idempotently, or the promise is broken"
    );
    assert!(converted <= parsed);
    assert!(identical <= converted);

    // The corpus is every SVG file in the tree, counted here independently of
    // the code that measured it.
    let mut expected = Vec::new();
    collect_fixtures(&corpus_dir(), &mut expected);
    assert_eq!(files, expected.len(), "the receipt counts every fixture");

    // Every rejection is attributed to one error kind, and the kinds add up.
    assert_eq!(
        summed(corpus, "rejected_by_error"),
        rejected,
        "every rejection has a kind"
    );

    // The fixture list is the corpus, in path order, and its rows agree with the
    // totals.
    let Some(Array(fixtures)) = member(corpus, "fixtures") else {
        panic!("the receipt lists the fixtures");
    };
    assert_eq!(fixtures.len(), files);
    let paths: Vec<&String> = fixtures
        .iter()
        .filter_map(|fixture| member(fixture, "path"))
        .filter_map(|path| match path {
            Text(path) => Some(path),
            _ => None,
        })
        .collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted, "the fixtures are listed in path order");

    let mut rows_idempotent = 0;
    let mut rows_converted = 0;
    let mut rows_identical = 0;
    let mut rows_losses = 0;
    for fixture in fixtures.iter() {
        match member(fixture, "parsed") {
            Some(Bool(true)) => {
                assert!(member(fixture, "error").is_none());
                if member(fixture, "serialize_idempotent") == Some(&Bool(true)) {
                    rows_idempotent += 1;
                }
                match member(fixture, "vim_converted") {
                    Some(Bool(true)) => {
                        rows_converted += 1;
                        assert!(member(fixture, "vim_error").is_none());
                        if member(fixture, "vim_round_trip_identical") == Some(&Bool(true)) {
                            rows_identical += 1;
                        }
                    }
                    Some(Bool(false)) => {
                        assert!(member(fixture, "vim_error").is_some());
                        assert!(member(fixture, "vim_round_trip_identical").is_none());
                    }
                    _ => panic!("a parsed fixture either converts or is refused"),
                }
                if let Some(Number(losses)) = member(fixture, "losses_reported") {
                    rows_losses += *losses as usize;
                }
            }
            Some(Bool(false)) => assert!(member(fixture, "error").is_some()),
            _ => panic!("a fixture either parses or is rejected"),
        }
    }
    assert_eq!(rows_idempotent, idempotent);
    assert_eq!(rows_converted, converted);
    assert_eq!(rows_identical, identical);
    assert_eq!(rows_losses, count(corpus, "losses_reported"));
}

#[test]
fn the_fuzz_section_is_the_target_inventory() {
    let receipt = receipt();
    let fuzz = get(&receipt, &["fuzz"]).expect("a fuzz section");
    let Some(Array(targets)) = member(fuzz, "targets") else {
        panic!("the receipt inventories the fuzz targets");
    };
    let mut expected: Vec<String> = fs::read_dir(fuzz_target_dir())
        .unwrap_or_else(|error| panic!("cannot read the fuzz target directory: {error}"))
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("rs"))
        .filter_map(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .map(String::from)
        })
        .collect();
    expected.sort();
    let inventoried: Vec<String> = targets
        .iter()
        .filter_map(|target| match target {
            Text(name) => Some(name.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(inventoried, expected);
    // Run counts are the fuzzing workflow's to report, not something these
    // crates can measure.
    assert_eq!(keys(fuzz), ["targets"]);
}

/// The keys of an object, in the order the document holds them.
fn keys(value: &Json) -> Vec<&str> {
    match value {
        Object(entries) => entries.iter().map(|(key, _)| key.as_str()).collect(),
        _ => Vec::new(),
    }
}

/// The coverage section of the receipt.
fn coverage_of(receipt: &Json) -> &Json {
    get(receipt, &["coverage"]).expect("a coverage section")
}

/// One section of the coverage.
fn section_of<'a>(receipt: &'a Json, name: &str) -> &'a Json {
    get(receipt, &["coverage", name]).unwrap_or_else(|| panic!("a {name} coverage section"))
}

/// The corpus section of the receipt.
fn corpus_of(receipt: &Json) -> &Json {
    get(receipt, &["corpus"]).expect("a corpus section")
}

/// Follows a path of object keys into a document.
fn get<'a>(value: &'a Json, path: &[&str]) -> Option<&'a Json> {
    let mut current = value;
    for key in path {
        current = member(current, key)?;
    }
    Some(current)
}

/// The value of one key of an object.
fn member<'a>(value: &'a Json, key: &str) -> Option<&'a Json> {
    match value {
        Object(entries) => entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value),
        _ => None,
    }
}

/// One count of the receipt.
fn count(value: &Json, key: &str) -> usize {
    match member(value, key) {
        Some(Number(count)) => *count as usize,
        _ => panic!("the receipt reports `{key}` as a count"),
    }
}

/// One list of names of the receipt.
fn names(value: &Json, key: &str) -> Vec<String> {
    match member(value, key) {
        Some(Array(values)) => values
            .iter()
            .filter_map(|value| match value {
                Text(name) => Some(name.clone()),
                _ => None,
            })
            .collect(),
        _ => panic!("the receipt reports `{key}` as a list of names"),
    }
}

/// The sum of every count in an object of counts.
fn summed(value: &Json, key: &str) -> usize {
    match member(value, key) {
        Some(Object(entries)) => entries
            .iter()
            .map(|(_, value)| match value {
                Number(count) => *count as usize,
                _ => 0,
            })
            .sum(),
        _ => panic!("the receipt reports `{key}` as an object of counts"),
    }
}

/// How many elements of the corpus stayed untyped.
fn untyped_elements(section: &Json) -> usize {
    summed(section, "corpus_untyped_elements")
}

/// Collects the SVG files under `dir`, counted independently of the receipt.
fn collect_fixtures(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            collect_fixtures(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("svg") {
            out.push(path);
        }
    }
}

// ---------------------------------------------------------------------------
// A JSON reader, so that "the receipt is valid JSON" is checked against the
// grammar rather than against the writer that produced it.

/// A parsed JSON value.
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(u64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// Parses a JSON document, requiring the whole text to be one value.
fn parse(text: &str) -> Result<Json, String> {
    let mut parser = Parser {
        text: text.as_bytes(),
        position: 0,
    };
    let value = parser.value()?;
    parser.whitespace();
    if parser.position == parser.text.len() {
        Ok(value)
    } else {
        Err(format!("trailing byte at offset {}", parser.position))
    }
}

/// A recursive-descent reader of the JSON grammar.
struct Parser<'a> {
    text: &'a [u8],
    position: usize,
}

impl Parser<'_> {
    fn value(&mut self) -> Result<Json, String> {
        self.whitespace();
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(Json::String),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'n') => self.literal("null", Json::Null),
            Some(byte) if byte == b'-' || byte.is_ascii_digit() => self.number(),
            _ => Err(format!("expected a value at offset {}", self.position)),
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.expect(b'{')?;
        let mut entries: Vec<(String, Json)> = Vec::new();
        loop {
            self.whitespace();
            if self.peek() == Some(b'}') {
                self.position += 1;
                return Ok(Json::Object(entries));
            }
            if !entries.is_empty() {
                self.expect(b',')?;
                self.whitespace();
            }
            let key = self.string()?;
            self.whitespace();
            self.expect(b':')?;
            let value = self.value()?;
            entries.push((key, value));
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.expect(b'[')?;
        let mut values: Vec<Json> = Vec::new();
        loop {
            self.whitespace();
            if self.peek() == Some(b']') {
                self.position += 1;
                return Ok(Json::Array(values));
            }
            if !values.is_empty() {
                self.expect(b',')?;
                self.whitespace();
            }
            values.push(self.value()?);
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut text = String::new();
        loop {
            let byte = self
                .take()
                .ok_or_else(|| format!("unterminated string at offset {}", self.position))?;
            match byte {
                b'"' => return Ok(text),
                b'\\' => {
                    let escape = self.take().ok_or_else(|| {
                        format!("unterminated escape at offset {}", self.position)
                    })?;
                    match escape {
                        b'"' => text.push('"'),
                        b'\\' => text.push('\\'),
                        b'/' => text.push('/'),
                        b'b' => text.push('\u{8}'),
                        b'f' => text.push('\u{c}'),
                        b'n' => text.push('\n'),
                        b'r' => text.push('\r'),
                        b't' => text.push('\t'),
                        b'u' => {
                            let code = self.hexadecimal()?;
                            let character = char::from_u32(code)
                                .ok_or_else(|| format!("surrogate at offset {}", self.position))?;
                            text.push(character);
                        }
                        _ => return Err(format!("unknown escape at offset {}", self.position)),
                    }
                }
                byte if byte.is_ascii_control() => {
                    return Err(format!(
                        "control byte in a string at offset {}",
                        self.position
                    ))
                }
                byte if byte.is_ascii() => text.push(char::from(byte)),
                _ => {
                    return Err(format!(
                        "non-ASCII byte in a string at offset {}",
                        self.position
                    ))
                }
            }
        }
    }

    fn hexadecimal(&mut self) -> Result<u32, String> {
        let mut code = 0u32;
        for _ in 0..4 {
            let digit = self
                .take()
                .ok_or_else(|| format!("truncated escape at offset {}", self.position))?;
            let value = (digit as char)
                .to_digit(16)
                .ok_or_else(|| format!("not a hex digit at offset {}", self.position))?;
            code = code * 16 + value;
        }
        Ok(code)
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.position;
        while self.peek().is_some_and(|byte| {
            byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E')
        }) {
            self.position += 1;
        }
        let text = std::str::from_utf8(&self.text[start..self.position])
            .map_err(|_| format!("not a number at offset {start}"))?;
        text.parse::<u64>()
            .map(Json::Number)
            .map_err(|_| format!("`{text}` at offset {start} is not an unsigned number"))
    }

    fn literal(&mut self, text: &str, value: Json) -> Result<Json, String> {
        if self.text[self.position..].starts_with(text.as_bytes()) {
            self.position += text.len();
            Ok(value)
        } else {
            Err(format!("expected `{text}` at offset {}", self.position))
        }
    }

    fn whitespace(&mut self) {
        while self
            .peek()
            .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
        {
            self.position += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.position).copied()
    }

    fn take(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.position += 1;
        Some(byte)
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        match self.peek() {
            Some(found) if found == byte => {
                self.position += 1;
                Ok(())
            }
            _ => Err(format!(
                "expected `{}` at offset {}",
                char::from(byte),
                self.position
            )),
        }
    }
}
