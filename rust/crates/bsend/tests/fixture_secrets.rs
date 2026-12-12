//! Guard against committing real site passkeys inside test fixtures.
//!
//! Fixtures are copied from live sites. A 32-hex value after `passkey=` is a
//! credential unless it is one of the explicit placeholders below. The check
//! reads bytes on purpose so the binary `.torrent` samples are covered too.

use std::fs;
use std::path::{Path, PathBuf};

const PLACEHOLDERS: [&[u8]; 2] = [
    b"0123456789abcdef0123456789abcdef",
    b"deadbeefdeadbeefdeadbeefdeadbeef",
];

#[test]
fn fixtures_use_only_placeholder_passkeys() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../Tests/BoxSendTests/Fixtures");
    assert!(
        root.is_dir(),
        "fixture directory not found: {}",
        root.display()
    );

    let mut violations = Vec::new();
    visit(&root, &mut violations);
    assert!(
        violations.is_empty(),
        "测试夹具里有非占位 passkey，请替换成 {}:\n{}",
        String::from_utf8_lossy(PLACEHOLDERS[0]),
        violations.join("\n")
    );
}

fn visit(dir: &Path, violations: &mut Vec<String>) {
    let entries = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("read fixture directory {}: {err}", dir.display()));
    for entry in entries {
        let entry =
            entry.unwrap_or_else(|err| panic!("read fixture entry in {}: {err}", dir.display()));
        let path = entry.path();
        if path.is_dir() {
            visit(&path, violations);
        } else if path.is_file() {
            check_file(&path, violations);
        }
    }
}

fn check_file(path: &Path, violations: &mut Vec<String>) {
    let bytes =
        fs::read(path).unwrap_or_else(|err| panic!("read fixture {}: {err}", path.display()));
    let needle = b"passkey=";
    let mut from = 0;
    while let Some(offset) = find(&bytes[from..], needle) {
        let start = from + offset + needle.len();
        let end = start.saturating_add(32);
        if end <= bytes.len()
            && bytes[start..end].iter().all(u8::is_ascii_hexdigit)
            && !PLACEHOLDERS
                .iter()
                .any(|placeholder| *placeholder == &bytes[start..end])
        {
            violations.push(format!(
                "{}: 第 {} 字节附近有非占位 passkey",
                display_path(path),
                start
            ));
        }
        from = start;
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn display_path(path: &Path) -> String {
    path.strip_prefix(repo_root())
        .unwrap_or(path)
        .display()
        .to_string()
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("repository root")
        .to_path_buf()
}
