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

fn assert_schema_closed(schema: &JsonValue, path: &str) {
    let obj = schema.as_object();
    assert!(!obj.is_empty(), "{path}: schema must be non-empty");
    if let Some(any_of) = obj.get("anyOf") {
        let branches = any_of.as_array();
        assert!(!branches.is_empty(), "{path}: anyOf must be non-empty");
        for (idx, branch) in branches.iter().enumerate() {
            assert_schema_closed(branch, &format!("{path}.anyOf[{idx}]"));
        }
        return;
    }
    let schema_type = obj
        .get("type")
        .unwrap_or_else(|| panic!("{path}: missing type"))
        .as_str();
    match schema_type {
        "object" => {
            assert!(
                !obj.get("additionalProperties")
                    .unwrap_or_else(|| panic!("{path}: missing additionalProperties"))
                    .as_bool(),
                "{path}: additionalProperties must be false"
            );
            let props = obj
                .get("properties")
                .unwrap_or_else(|| panic!("{path}: missing properties"))
                .as_object();
            for (k, v) in props {
                assert_schema_closed(v, &format!("{path}.properties.{k}"));
            }
        }
        "array" => {
            let items = obj
                .get("items")
                .unwrap_or_else(|| panic!("{path}: array schema must declare closed items"));
            assert_schema_closed(items, &format!("{path}.items"));
            if let Some(prefix) = obj.get("prefixItems") {
                for (idx, item) in prefix.as_array().iter().enumerate() {
                    assert_schema_closed(item, &format!("{path}.prefixItems[{idx}]"));
                }
            }
        }
        "string" | "integer" | "number" | "boolean" | "null" => {}
        other => panic!("{path}: unsupported schema type '{other}'"),
    }
}

fn validate_against_schema(value: &JsonValue, schema: &JsonValue, path: &str) -> Result<(), String> {
    let obj = schema.as_object();
    if let Some(any_of) = obj.get("anyOf") {
        for branch in any_of.as_array() {
            if validate_against_schema(value, branch, path).is_ok() {
                return Ok(());
            }
        }
        return Err(format!("{path}: value matched no anyOf branch"));
    }
    let schema_type = obj
        .get("type")
        .ok_or_else(|| format!("{path}: missing type"))?
        .as_str();
    match schema_type {
        "boolean" => match value {
            JsonValue::Bool(_) => Ok(()),
            other => Err(format!("{path}: expected boolean, got {other:?}")),
        },
        "string" => match value {
            JsonValue::Str(s) => {
                if let Some(min_len) = obj.get("minLength") {
                    let min: usize = match min_len {
                        JsonValue::Num(n) => n.parse().unwrap_or(0),
                        _ => 0,
                    };
                    if s.chars().count() < min {
                        return Err(format!("{path}: string too short (< {min})"));
                    }
                }
                if let Some(enum_vals) = obj.get("enum") {
                    if !enum_vals.as_array().iter().any(|v| v.as_str() == s) {
                        return Err(format!("{path}: string '{s}' not in enum"));
                    }
                }
                Ok(())
            }
            other => Err(format!("{path}: expected string, got {other:?}")),
        },
        "integer" => match value {
            JsonValue::Num(n) => {
                if n.contains('.') || n.contains('e') || n.contains('E') {
                    return Err(format!("{path}: expected integer, got {n}"));
                }
                let parsed: i128 = n.parse().map_err(|_| format!("{path}: invalid int {n}"))?;
                if let Some(min_v) = obj.get("minimum") {
                    if let JsonValue::Num(mn) = min_v {
                        let min: i128 = mn.parse().unwrap_or(0);
                        if parsed < min {
                            return Err(format!("{path}: integer {parsed} < minimum {min}"));
                        }
                    }
                }
                Ok(())
            }
            other => Err(format!("{path}: expected integer, got {other:?}")),
        },
        "object" => match value {
            JsonValue::Object(map) => {
                let props = obj
                    .get("properties")
                    .ok_or_else(|| format!("{path}: missing properties"))?
                    .as_object();
                if let Some(req) = obj.get("required") {
                    for r in req.as_array() {
                        let key = r.as_str();
                        if !map.contains_key(key) {
                            return Err(format!("{path}: missing required key '{key}'"));
                        }
                    }
                }
                if obj.get("additionalProperties").is_some_and(|v| !v.as_bool()) {
                    for k in map.keys() {
                        if !props.contains_key(k) {
                            return Err(format!("{path}: unexpected property '{k}'"));
                        }
                    }
                }
                for (k, v) in map {
                    if let Some(prop_schema) = props.get(k) {
                        validate_against_schema(v, prop_schema, &format!("{path}.{k}"))?;
                    }
                }
                Ok(())
            }
            other => Err(format!("{path}: expected object, got {other:?}")),
        },
        "array" => match value {
            JsonValue::Array(items) => {
                if let Some(JsonValue::Num(n)) = obj.get("minItems") {
                    let min: usize = n.parse().unwrap_or(0);
                    if items.len() < min {
                        return Err(format!("{path}: len {} < minItems {min}", items.len()));
                    }
                }
                if let Some(JsonValue::Num(n)) = obj.get("maxItems") {
                    let max: usize = n.parse().unwrap_or(usize::MAX);
                    if items.len() > max {
                        return Err(format!("{path}: len {} > maxItems {max}", items.len()));
                    }
                }
                let prefix = obj.get("prefixItems").map(|v| v.as_array());
                let fallback = obj
                    .get("items")
                    .ok_or_else(|| format!("{path}: missing items"))?;
                for (idx, item) in items.iter().enumerate() {
                    let item_schema = prefix
                        .and_then(|p| p.get(idx))
                        .unwrap_or(fallback);
                    validate_against_schema(item, item_schema, &format!("{path}[{idx}]"))?;
                }
                Ok(())
            }
            other => Err(format!("{path}: expected array, got {other:?}")),
        },
        other => Err(format!("{path}: unsupported schema type '{other}'")),
    }
}

fn measurement_to_json(m: &fixos_fs::Measurement) -> JsonValue {
    let mut map = BTreeMap::new();
    map.insert("bytes".to_owned(), JsonValue::Num(m.bytes.to_string()));
    map.insert("entries".to_owned(), JsonValue::Num(m.entries.to_string()));
    map.insert("mtime_ns".to_owned(), JsonValue::Num(m.mtime_ns.to_string()));
    map.insert("atime_ns".to_owned(), JsonValue::Num(m.atime_ns.to_string()));
    map.insert(
        "errors".to_owned(),
        JsonValue::Array(m.errors.iter().cloned().map(JsonValue::Str).collect()),
    );
    JsonValue::Object(map)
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

        let output_schema = op
            .get("outputSchema")
            .unwrap_or_else(|| panic!("missing outputSchema for {op_id}"));
        assert_schema_closed(output_schema, &format!("{op_id}.outputSchema"));
    }
}

#[test]
fn runtime_refs_live_invoke_all_six_operations() {
    let (_root, manifest) = load_manifest();
    let mut output_schemas: BTreeMap<&str, &JsonValue> = BTreeMap::new();
    for v in manifest.as_object()["operations"].as_array() {
        let op = v.as_object();
        output_schemas.insert(op["id"].as_str(), &op["outputSchema"]);
    }
    for expected_id in EXPECTED_OP_IDS {
        assert!(
            output_schemas.contains_key(expected_id),
            "missing operation id in manifest: {expected_id}"
        );
    }

    // 1. encode_fixos_json_string
    let encoded = fixos_fs::json_string("a\n\"\\\t");
    assert_eq!(encoded, "\"a\\u000a\\\"\\\\\\u0009\"");
    validate_against_schema(
        &JsonValue::Str(encoded),
        output_schemas["encode_fixos_json_string"],
        "encode_fixos_json_string",
    )
    .expect("encode_fixos_json_string outputSchema");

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
    validate_against_schema(
        &measurement_to_json(&measured),
        output_schemas["measure_fixos_path"],
        "measure_fixos_path",
    )
    .expect("measure_fixos_path outputSchema");

    // 3. measure_fixos_batch
    let batch = fixos_fs::measure_batch(&[&sub_a, &sub_b], &[]);
    assert_eq!(batch.len(), 2);
    assert!(batch[0].1.errors.is_empty());
    assert!(batch[1].1.errors.is_empty());
    assert!(batch[1].1.bytes > batch[0].1.bytes);
    let batch_json = JsonValue::Array(
        batch
            .iter()
            .map(|(p, m)| {
                JsonValue::Array(vec![
                    JsonValue::Str(p.to_string_lossy().into_owned()),
                    measurement_to_json(m),
                ])
            })
            .collect(),
    );
    validate_against_schema(
        &batch_json,
        output_schemas["measure_fixos_batch"],
        "measure_fixos_batch",
    )
    .expect("measure_fixos_batch outputSchema");

    // 4. scan_fixos_directory
    let scanned = fixos_fs::scan_dir(&fixture.path, 0, &exclude);
    assert!(scanned.errors.is_empty());
    assert_eq!(scanned.entries.len(), 2);
    assert_eq!(scanned.entries[0].name, "sub_b");
    assert_eq!(scanned.entries[1].name, "sub_a");
    let mut scan_map = BTreeMap::new();
    scan_map.insert(
        "entries".to_owned(),
        JsonValue::Array(
            scanned
                .entries
                .iter()
                .map(|e| {
                    let mut em = BTreeMap::new();
                    em.insert("name".to_owned(), JsonValue::Str(e.name.clone()));
                    em.insert(
                        "path".to_owned(),
                        JsonValue::Str(e.path.to_string_lossy().into_owned()),
                    );
                    em.insert("measurement".to_owned(), measurement_to_json(&e.measurement));
                    JsonValue::Object(em)
                })
                .collect(),
        ),
    );
    scan_map.insert(
        "errors".to_owned(),
        JsonValue::Array(scanned.errors.iter().cloned().map(JsonValue::Str).collect()),
    );
    validate_against_schema(
        &JsonValue::Object(scan_map),
        output_schemas["scan_fixos_directory"],
        "scan_fixos_directory",
    )
    .expect("scan_fixos_directory outputSchema");

    // 5. discover_fixos_projects
    let markers: Vec<OsString> = vec!["Cargo.toml".into()];
    let prune: Vec<OsString> = vec!["target".into()];
    let discovered = fixos_fs::discover(&fixture.path, 4, &markers, &prune);
    assert!(discovered.errors.is_empty());
    assert_eq!(discovered.roots, vec![sub_a]);
    let mut disc_map = BTreeMap::new();
    disc_map.insert(
        "roots".to_owned(),
        JsonValue::Array(
            discovered
                .roots
                .iter()
                .map(|p| JsonValue::Str(p.to_string_lossy().into_owned()))
                .collect(),
        ),
    );
    disc_map.insert(
        "errors".to_owned(),
        JsonValue::Array(discovered.errors.iter().cloned().map(JsonValue::Str).collect()),
    );
    validate_against_schema(
        &JsonValue::Object(disc_map),
        output_schemas["discover_fixos_projects"],
        "discover_fixos_projects",
    )
    .expect("discover_fixos_projects outputSchema");

    // 6. scan_fixos_large_files
    let large = fixos_fs::large_files(&[&fixture.path], 1024, 10, 10_000, 10_000);
    assert_eq!(large.status, "complete");
    assert!(large.complete);
    assert_eq!(large.errors, 0);
    assert!(large.files.iter().any(|f| f.path.ends_with("large.bin")));
    let mut lf_map = BTreeMap::new();
    lf_map.insert("status".to_owned(), JsonValue::Str(large.status.clone()));
    lf_map.insert("complete".to_owned(), JsonValue::Bool(large.complete));
    lf_map.insert(
        "budget_exhausted".to_owned(),
        JsonValue::Bool(large.budget_exhausted),
    );
    lf_map.insert(
        "entries_scanned".to_owned(),
        JsonValue::Num(large.entries_scanned.to_string()),
    );
    lf_map.insert(
        "large_paths".to_owned(),
        JsonValue::Num(large.large_paths.to_string()),
    );
    lf_map.insert(
        "unique_large_files".to_owned(),
        JsonValue::Num(large.unique_large_files.to_string()),
    );
    lf_map.insert(
        "hardlink_paths_deduplicated".to_owned(),
        JsonValue::Num(large.hardlink_paths_deduplicated.to_string()),
    );
    lf_map.insert(
        "symlinks_skipped".to_owned(),
        JsonValue::Num(large.symlinks_skipped.to_string()),
    );
    lf_map.insert(
        "mounts_skipped".to_owned(),
        JsonValue::Num(large.mounts_skipped.to_string()),
    );
    lf_map.insert(
        "pseudo_filesystems_skipped".to_owned(),
        JsonValue::Num(large.pseudo_filesystems_skipped.to_string()),
    );
    lf_map.insert("errors".to_owned(), JsonValue::Num(large.errors.to_string()));
    lf_map.insert(
        "error_samples".to_owned(),
        JsonValue::Array(
            large
                .error_samples
                .iter()
                .map(|(p, c)| JsonValue::Array(vec![JsonValue::Str(p.clone()), JsonValue::Num(c.to_string())]))
                .collect(),
        ),
    );
    lf_map.insert(
        "files".to_owned(),
        JsonValue::Array(
            large
                .files
                .iter()
                .map(|f| {
                    let mut fm = BTreeMap::new();
                    fm.insert("path".to_owned(), JsonValue::Str(f.path.clone()));
                    fm.insert("non_utf8".to_owned(), JsonValue::Bool(f.non_utf8));
                    fm.insert("logical_bytes".to_owned(), JsonValue::Num(f.logical_bytes.to_string()));
                    fm.insert("allocated_bytes".to_owned(), JsonValue::Num(f.allocated_bytes.to_string()));
                    fm.insert("dev".to_owned(), JsonValue::Num(f.dev.to_string()));
                    fm.insert("ino".to_owned(), JsonValue::Num(f.ino.to_string()));
                    fm.insert("nlink".to_owned(), JsonValue::Num(f.nlink.to_string()));
                    fm.insert("uid".to_owned(), JsonValue::Num(f.uid.to_string()));
                    fm.insert("mtime_ns".to_owned(), JsonValue::Num(f.mtime_ns.to_string()));
                    fm.insert(
                        "observed_paths".to_owned(),
                        JsonValue::Array(f.observed_paths.iter().cloned().map(JsonValue::Str).collect()),
                    );
                    JsonValue::Object(fm)
                })
                .collect(),
        ),
    );
    validate_against_schema(
        &JsonValue::Object(lf_map.clone()),
        output_schemas["scan_fixos_large_files"],
        "scan_fixos_large_files",
    )
    .expect("scan_fixos_large_files outputSchema");

    // Negative checks: extra property, wrong tuple arity, invalid status enum, wrong type
    let mut extra_m = measurement_to_json(&measured);
    if let JsonValue::Object(ref mut m) = extra_m {
        m.insert("extra".to_owned(), JsonValue::Bool(true));
    }
    assert!(validate_against_schema(&extra_m, output_schemas["measure_fixos_path"], "neg_extra").is_err());

    let bad_tuple = JsonValue::Array(vec![JsonValue::Array(vec![JsonValue::Str("/only-one".to_owned())])]);
    assert!(validate_against_schema(&bad_tuple, output_schemas["measure_fixos_batch"], "neg_arity").is_err());

    let mut bad_status = lf_map;
    bad_status.insert("status".to_owned(), JsonValue::Str("bogus".to_owned()));
    assert!(validate_against_schema(
        &JsonValue::Object(bad_status),
        output_schemas["scan_fixos_large_files"],
        "neg_status",
    )
    .is_err());

    assert!(validate_against_schema(
        &JsonValue::Bool(true),
        output_schemas["encode_fixos_json_string"],
        "neg_type",
    )
    .is_err());
}
