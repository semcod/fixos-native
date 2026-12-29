//! Conformance tests for the closed DockURI v1 catalog (`src/dockuri.json`).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const EXPECTED_SCHEMA: &str = "wellmanifest.dockuri/manifest/v1";
const EXPECTED_APP: &str = "semcod-fixos-native";
const EXPECTED_VERSION: &str = "1.0.0";
const EXPECTED_REPOSITORY: &str = "https://github.com/semcod/fixos-native";
const EXPECTED_AUTHORITY: &str = "catalog_only_no_execution_grant";
const EXPECTED_URI_PREFIX: &str = "proc://semcod-fixos-native/";
const EXPECTED_OP_IDS: &[&str] = &[
    "encode_fixos_json_string",
    "measure_fixos_path",
    "measure_fixos_batch",
    "scan_fixos_directory",
    "discover_fixos_projects",
    "scan_fixos_large_files",
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum JsonValue {
    Object(BTreeMap<String, JsonValue>),
    Array(Vec<JsonValue>),
    Str(String),
    Bool(bool),
    Num(String),
    Null,
}

impl JsonValue {
    fn as_object(&self) -> &BTreeMap<String, JsonValue> {
        match self {
            JsonValue::Object(map) => map,
            other => panic!("expected JSON object, got {other:?}"),
        }
    }

    fn as_array(&self) -> &[JsonValue] {
        match self {
            JsonValue::Array(items) => items,
            other => panic!("expected JSON array, got {other:?}"),
        }
    }

    fn as_str(&self) -> &str {
        match self {
            JsonValue::Str(s) => s,
            other => panic!("expected JSON string, got {other:?}"),
        }
    }

    fn as_bool(&self) -> bool {
        match self {
            JsonValue::Bool(b) => *b,
            other => panic!("expected JSON bool, got {other:?}"),
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, expected: u8) {
        assert_eq!(
            self.peek(),
            Some(expected),
            "expected {:?} at byte {}",
            expected as char,
            self.pos
        );
        self.pos += 1;
    }

    fn parse_root(&mut self) -> JsonValue {
        let value = self.parse_value();
        self.skip_ws();
        assert_eq!(
            self.pos,
            self.bytes.len(),
            "unexpected trailing JSON at byte {}",
            self.pos
        );
        value
    }

    fn parse_value(&mut self) -> JsonValue {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => JsonValue::Str(self.parse_string()),
            Some(b't') => {
                self.expect_literal(b"true");
                JsonValue::Bool(true)
            }
            Some(b'f') => {
                self.expect_literal(b"false");
                JsonValue::Bool(false)
            }
            Some(b'n') => {
                self.expect_literal(b"null");
                JsonValue::Null
            }
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            other => panic!("unexpected JSON byte {other:?} at {}", self.pos),
        }
    }

    fn expect_literal(&mut self, literal: &[u8]) {
        let end = self.pos + literal.len();
        assert_eq!(
            self.bytes.get(self.pos..end),
            Some(literal),
            "expected literal {:?} at byte {}",
            std::str::from_utf8(literal),
            self.pos
        );
        self.pos = end;
    }

    fn parse_object(&mut self) -> JsonValue {
        self.expect(b'{');
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return JsonValue::Object(map);
        }
        loop {
            self.skip_ws();
            let key = self.parse_string();
            self.skip_ws();
            self.expect(b':');
            let value = self.parse_value();
            assert!(
                map.insert(key.clone(), value).is_none(),
                "duplicate JSON key: {key}"
            );
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                other => panic!("expected ',' or '}}' at byte {}, got {other:?}", self.pos),
            }
        }
        JsonValue::Object(map)
    }

    fn parse_array(&mut self) -> JsonValue {
        self.expect(b'[');
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return JsonValue::Array(items);
        }
        loop {
            items.push(self.parse_value());
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                other => panic!("expected ',' or ']' at byte {}, got {other:?}", self.pos),
            }
        }
        JsonValue::Array(items)
    }

    fn parse_string(&mut self) -> String {
        self.expect(b'"');
        let mut out = String::new();
        while let Some(b) = self.peek() {
            self.pos += 1;
            match b {
                b'"' => return out,
                b'\\' => {
                    let esc = self.peek().expect("unterminated escape sequence");
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = std::str::from_utf8(
                                self.bytes
                                    .get(self.pos..self.pos + 4)
                                    .expect("truncated unicode escape"),
                            )
                            .expect("invalid unicode escape bytes");
                            let code = u32::from_str_radix(hex, 16)
                                .expect("invalid unicode escape hex");
                            let ch = char::from_u32(code).expect("invalid unicode scalar");
                            out.push(ch);
                            self.pos += 4;
                        }
                        other => panic!("unsupported escape '\\{}'", other as char),
                    }
                }
                other => {
                    if other < 0x80 {
                        out.push(other as char);
                    } else {
                        let start = self.pos - 1;
                        let tail = std::str::from_utf8(&self.bytes[start..])
                            .expect("invalid UTF-8 in JSON string");
                        let ch = tail.chars().next().expect("missing UTF-8 char");
                        out.push(ch);
                        self.pos = start + ch.len_utf8();
                    }
                }
            }
        }
        panic!("unterminated JSON string");
    }

    fn parse_number(&mut self) -> JsonValue {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b'0'..=b'9') = self.peek() {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while let Some(b'0'..=b'9') = self.peek() {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while let Some(b'0'..=b'9') = self.peek() {
                self.pos += 1;
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos])
            .expect("invalid number bytes")
            .to_owned();
        JsonValue::Num(raw)
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("packages dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn load_manifest() -> (PathBuf, JsonValue) {
    let root = repo_root();
    let manifest_path = root.join("src").join("dockuri.json");
    let raw = fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", manifest_path.display()));
    let parsed = JsonParser::new(&raw).parse_root();
    (root, parsed)
}

struct TempFixture {
    path: PathBuf,
}

impl TempFixture {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "fixos-dockuri-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("create temp fixture");
        Self { path }
    }
}

impl Drop for TempFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn manifest_structure_and_closed_schemas() {
    let (root, manifest) = load_manifest();
    let obj = manifest.as_object();

    assert_eq!(obj["schema"].as_str(), EXPECTED_SCHEMA);
    assert_eq!(obj["app"].as_str(), EXPECTED_APP);
    assert_eq!(obj["version"].as_str(), EXPECTED_VERSION);
    assert_eq!(obj["repository"].as_str(), EXPECTED_REPOSITORY);
    assert_eq!(obj["authority"].as_str(), EXPECTED_AUTHORITY);
    assert!(!obj["grants_execution_authority"].as_bool());

    let operations = obj["operations"].as_array();
    assert_eq!(operations.len(), EXPECTED_OP_IDS.len());

    let allowed_effects: BTreeSet<&str> = ["pure", "read"].into_iter().collect();
    let mut seen_ids = BTreeSet::new();
    let mut seen_uris = BTreeSet::new();

    for op_val in operations {
        let op = op_val.as_object();
        let op_id = op["id"].as_str();
        assert!(!op_id.is_empty());
        assert!(seen_ids.insert(op_id), "duplicate op id: {op_id}");

        let uri = op["uri"].as_str();
        assert!(
            uri.starts_with(EXPECTED_URI_PREFIX),
            "unexpected uri prefix: {uri}"
        );
        assert!(uri.ends_with("/v1"), "unexpected uri suffix: {uri}");
        assert!(seen_uris.insert(uri), "duplicate uri: {uri}");

        let description = op["description"].as_str();
        assert!(!description.is_empty());

        let effects = op["effects"].as_array();
        assert!(!effects.is_empty());
        for eff in effects {
            let eff_str = eff.as_str();
            assert!(
                allowed_effects.contains(eff_str),
                "unexpected effect {eff_str} in {op_id}"
            );
        }

        let runtime_ref = op["runtimeRef"].as_str();
        let (rel_path, symbol) = runtime_ref
            .split_once(':')
            .unwrap_or_else(|| panic!("runtimeRef missing ':' separator: {runtime_ref}"));
        assert!(!symbol.is_empty());
        let src_path = root.join(rel_path);
        assert!(
            src_path.is_file(),
            "runtimeRef target missing: {}",
            src_path.display()
        );
        let source = fs::read_to_string(&src_path).expect("read runtimeRef source");
        let sig_inline = format!("pub fn {symbol}(");
        let sig_multiline = format!("pub fn {symbol}\n");
        assert!(
            source.contains(&sig_inline) || source.contains(&sig_multiline),
            "public function '{symbol}' not found in {}",
            src_path.display()
        );

        let schema = op["inputSchema"].as_object();
        assert_eq!(schema["type"].as_str(), "object");
        assert!(
            !schema["additionalProperties"].as_bool(),
            "inputSchema must set additionalProperties=false for {op_id}"
        );
        let _props = schema["properties"].as_object();
    }
}

#[test]
fn runtime_refs_live_invoke_all_six_operations() {
    let (_root, manifest) = load_manifest();
    let op_ids: BTreeSet<&str> = manifest.as_object()["operations"]
        .as_array()
        .iter()
        .map(|v| v.as_object()["id"].as_str())
        .collect();
    for expected_id in EXPECTED_OP_IDS {
        assert!(
            op_ids.contains(expected_id),
            "missing operation id in manifest: {expected_id}"
        );
    }

    // 1. encode_fixos_json_string
    assert_eq!(
        fixos_fs::json_string("a\n\"\\\t"),
        "\"a\\u000a\\\"\\\\\\u0009\""
    );

    let fixture = TempFixture::new("live");
    let sub_a = fixture.path.join("sub_a");
    let sub_b = fixture.path.join("sub_b");
    let ignored = fixture.path.join("ignored");
    let target = sub_a.join("target");
    fs::create_dir_all(&target).expect("create target dir");
    fs::create_dir(&sub_b).expect("create sub_b");
    fs::create_dir(&ignored).expect("create ignored");

    fs::write(sub_a.join("Cargo.toml"), b"[package]\nname = \"demo\"\n").expect("write marker");
    fs::write(target.join("Cargo.toml"), b"[package]\nname = \"pruned\"\n")
        .expect("write pruned marker");
    fs::write(sub_b.join("large.bin"), vec![7u8; 65_536]).expect("write large file");
    fs::write(ignored.join("skip.bin"), vec![9u8; 16_384]).expect("write ignored file");

    let exclude: Vec<OsString> = vec!["ignored".into()];

    // 2. measure_fixos_path
    let measured = fixos_fs::measure(&fixture.path, &exclude);
    assert!(measured.errors.is_empty());
    assert!(measured.entries >= 2);
    assert!(measured.bytes > 0);
    let measured_full = fixos_fs::measure(&fixture.path, &[]);
    assert!(measured_full.entries > measured.entries);

    // 3. measure_fixos_batch
    let batch = fixos_fs::measure_batch(&[&sub_a, &sub_b], &[]);
    assert_eq!(batch.len(), 2);
    assert!(batch[0].1.errors.is_empty());
    assert!(batch[1].1.errors.is_empty());
    assert!(batch[1].1.bytes > batch[0].1.bytes);

    // 4. scan_fixos_directory
    let scanned = fixos_fs::scan_dir(&fixture.path, 0, &exclude);
    assert!(scanned.errors.is_empty());
    assert_eq!(scanned.entries.len(), 2);
    assert_eq!(scanned.entries[0].name, "sub_b");
    assert_eq!(scanned.entries[1].name, "sub_a");

    // 5. discover_fixos_projects
    let markers: Vec<OsString> = vec!["Cargo.toml".into()];
    let prune: Vec<OsString> = vec!["target".into()];
    let discovered = fixos_fs::discover(&fixture.path, 4, &markers, &prune);
    assert!(discovered.errors.is_empty());
    assert_eq!(discovered.roots, vec![sub_a]);

    // 6. scan_fixos_large_files
    let large = fixos_fs::large_files(&[&fixture.path], 1024, 10, 10_000, 10_000);
    assert_eq!(large.status, "complete");
    assert!(large.complete);
    assert_eq!(large.errors, 0);
    assert!(large.files.iter().any(|f| f.path.ends_with("large.bin")));
}
