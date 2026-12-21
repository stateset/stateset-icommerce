//! Drift-prevention gate: a backend query reads every field of its filter.
//!
//! Text/filesystem based (no `sqlite`/`postgres` feature and no live database
//! needed), exactly like `backend_repository_parity.rs`.
//!
//! # Why
//!
//! A `*Filter` struct in `stateset-core` is a public promise: each field names
//! a way to narrow a list. A backend that accepts the struct and never reads
//! one of its fields returns every row and says nothing, so the caller acts on
//! a wrong answer. The same holds for `offset` (every page is the first page)
//! and for a `count` that drops predicates its `list` applies (the total no
//! longer describes the list).
//!
//! That defect was fixed one filter at a time for months (`postgres_warranty_filters.rs`,
//! `ap_list_date_filters.rs`, `invoice_list_filters.rs`, ...) and kept coming
//! back, because nothing failed when a new field or a new backend function
//! skipped one. This gate fails instead.
//!
//! # What it checks
//!
//! For every function under `src/sqlite/` and `src/postgres/` that takes a
//! core `*Filter` by value or reference:
//!
//! - it must read every non-paging field of that filter, either itself or
//!   through a function it passes the filter on to (a shared predicate
//!   builder, the `*_async` twin, `list` from `count`);
//! - if it pages (its own body emits `LIMIT` or reads `limit`), it must also
//!   read every paging field the filter has (`limit`, `offset`,
//!   `after_cursor`).
//!
//! A field a function has a real reason not to read goes in [`EXEMPT`] with
//! that reason. Stale exemptions fail, so the list cannot rot.
//!
//! The check is about reading, not about the SQL being right: behaviour is
//! covered by `sqlite_list_filters.rs` / `postgres_list_filters.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Fields that position a page rather than choose rows.
const PAGING: &[&str] = &["limit", "offset", "after_cursor"];

/// `(backend, function, filter, field, why)`. `backend` is `sqlite`,
/// `postgres` or `*` for both.
const EXEMPT: &[(&str, &str, &str, &str, &str)] = &[
    (
        "*",
        "get_history",
        "SerialHistoryFilter",
        "serial_id",
        "the serial is the method's own positional argument",
    ),
    (
        "postgres",
        "get_history_async",
        "SerialHistoryFilter",
        "serial_id",
        "the serial is the method's own positional argument",
    ),
    (
        "*",
        "get_account_transactions",
        "JournalEntryFilter",
        "account_id",
        "the account is the method's own positional argument",
    ),
    (
        "postgres",
        "get_account_transactions_async",
        "JournalEntryFilter",
        "account_id",
        "the account is the method's own positional argument",
    ),
];

struct Function {
    backend: &'static str,
    file: String,
    line: usize,
    name: String,
    filter: String,
    body: String,
    reads: BTreeSet<String>,
}

fn crate_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn rs_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).unwrap_or_else(|e| {
            panic!("filter_fields_applied: cannot read {}: {e}", dir.display())
        });
        for entry in entries {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// Blank out `//` comments, keeping line numbers. A `//` inside a string
/// literal (`"https://..."`) is cut too; none of the scanned shapes span one.
fn strip_line_comments(src: &str) -> String {
    src.lines()
        .map(|line| match line.find("//") {
            Some(idx) => &line[..idx],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Every `pub struct <Name>Filter { pub field: ... }` in `stateset-core`.
fn core_filters() -> BTreeMap<String, Vec<String>> {
    let core = crate_root().join("../stateset-core/src");
    let mut filters = BTreeMap::new();
    for file in rs_files(&core) {
        let src = fs::read_to_string(&file).expect("read core source");
        let mut lines = src.lines();
        while let Some(line) = lines.next() {
            let Some(rest) = line.strip_prefix("pub struct ") else { continue };
            let name: String =
                rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if !name.ends_with("Filter") || !rest[name.len()..].trim_start().starts_with('{') {
                continue;
            }
            let mut fields = Vec::new();
            for field_line in lines.by_ref() {
                if field_line.starts_with('}') {
                    break;
                }
                if let Some(decl) = field_line.trim_start().strip_prefix("pub ")
                    && let Some((field, _)) = decl.split_once(':')
                    && field.bytes().all(is_ident)
                {
                    fields.push(field.to_string());
                }
            }
            if !fields.is_empty() {
                filters.insert(name, fields);
            }
        }
    }
    filters
}

/// Index of the delimiter that closes the one opened at `open`.
fn matching(src: &[u8], open: usize, left: u8, right: u8) -> Option<usize> {
    let mut depth = 0_usize;
    for (offset, byte) in src[open..].iter().enumerate() {
        if *byte == left {
            depth += 1;
        } else if *byte == right {
            depth -= 1;
            if depth == 0 {
                return Some(open + offset);
            }
        }
    }
    None
}

/// Split an argument list on its top-level commas.
fn top_level_args(args: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0_i32, 0_usize);
    let bytes = args.as_bytes();
    for (i, byte) in bytes.iter().enumerate() {
        match byte {
            b'<' | b'(' | b'[' => depth += 1,
            // `->` in a closure type is not a closing angle bracket.
            b'>' if i > 0 && bytes[i - 1] == b'-' => {}
            b'>' | b')' | b']' => depth -= 1,
            b',' if depth == 0 => {
                out.push(&args[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&args[start..]);
    out
}

/// `(argument name, filter type)` when an argument's type is a core filter.
fn filter_argument<'a>(
    args: &'a str,
    filters: &BTreeMap<String, Vec<String>>,
) -> Option<(&'a str, String)> {
    for arg in top_level_args(args) {
        let Some((name, ty)) = arg.split_once(':') else { continue };
        let name = name.trim().trim_start_matches("mut ").trim();
        let ty = ty.trim().trim_start_matches('&').trim().trim_start_matches("mut ").trim();
        let ty = ty.split('<').next().unwrap_or(ty).trim();
        let ty = ty.rsplit("::").next().unwrap_or(ty);
        if filters.contains_key(ty) && name.bytes().all(is_ident) && !name.is_empty() {
            return Some((name, ty.to_string()));
        }
    }
    None
}

/// Does `body` contain `<owner> . <field>` as whole identifiers?
fn reads_field(body: &str, owner: &str, field: &str) -> bool {
    let bytes = body.as_bytes();
    let mut from = 0;
    while let Some(found) = body[from..].find(owner) {
        let start = from + found;
        from = start + owner.len();
        if start > 0 && (is_ident(bytes[start - 1]) || bytes[start - 1] == b'.') {
            continue;
        }
        let mut i = start + owner.len();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'.' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if body[i..].starts_with(field)
            && bytes.get(i + field.len()).is_none_or(|next| !is_ident(*next))
        {
            return true;
        }
    }
    false
}

/// Does `body` call a function named `name`?
fn calls(body: &str, name: &str) -> bool {
    let bytes = body.as_bytes();
    let mut from = 0;
    while let Some(found) = body[from..].find(name) {
        let start = from + found;
        from = start + name.len();
        if start > 0 && is_ident(bytes[start - 1]) {
            continue;
        }
        let rest = body[start + name.len()..].trim_start();
        if rest.starts_with('(') {
            return true;
        }
    }
    false
}

/// Names the filter argument is rebound to: `let mut adjusted = filter;`,
/// `let f = &filter;`, `let f = filter.clone();`.
fn aliases(body: &str, arg: &str) -> Vec<String> {
    let mut names = vec![arg.to_string()];
    for statement in body.split(';') {
        let Some(let_at) = statement.rfind("let ") else { continue };
        let Some((lhs, rhs)) = statement[let_at + 4..].split_once('=') else { continue };
        let rhs = rhs.trim().trim_start_matches('&').trim();
        let rhs = rhs.strip_suffix(".clone()").unwrap_or(rhs);
        if rhs != arg {
            continue;
        }
        let lhs = lhs.trim().trim_start_matches("mut ").trim();
        let lhs = lhs.split(':').next().unwrap_or(lhs).trim();
        if !lhs.is_empty() && lhs.bytes().all(is_ident) {
            names.push(lhs.to_string());
        }
    }
    names
}

/// Fields bound by `let <Filter> { a, b, .. } = ...`.
fn destructured(body: &str, filter: &str, fields: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let pattern = format!("{filter} {{");
    let mut from = 0;
    while let Some(found) = body[from..].find(&pattern) {
        let open = from + found + pattern.len() - 1;
        from = open + 1;
        let Some(close) = matching(body.as_bytes(), open, b'{', b'}') else { continue };
        if !body[close + 1..].trim_start().starts_with('=') {
            continue;
        }
        for name in body[open + 1..close].split(',') {
            let name = name.split(':').next().unwrap_or(name).trim();
            if fields.iter().any(|f| f == name) {
                out.insert(name.to_string());
            }
        }
    }
    out
}

fn backend_functions(
    backend: &'static str,
    filters: &BTreeMap<String, Vec<String>>,
) -> Vec<Function> {
    let mut functions = Vec::new();
    for file in rs_files(&crate_root().join("src").join(backend)) {
        let src = strip_line_comments(&fs::read_to_string(&file).expect("read backend source"));
        let bytes = src.as_bytes();
        let mut from = 0;
        while let Some(found) = src[from..].find("fn ") {
            let at = from + found;
            from = at + 3;
            if at > 0 && is_ident(bytes[at - 1]) {
                continue;
            }
            let name_end = at + 3 + src[at + 3..].bytes().take_while(|b| is_ident(*b)).count();
            let name = &src[at + 3..name_end];
            let mut i = name_end;
            if bytes.get(i) == Some(&b'<') {
                let Some(close) = matching(bytes, i, b'<', b'>') else { continue };
                i = close + 1;
            }
            if name.is_empty() || bytes.get(i) != Some(&b'(') {
                continue;
            }
            let Some(args_end) = matching(bytes, i, b'(', b')') else { continue };
            let Some((arg, filter)) = filter_argument(&src[i + 1..args_end], filters) else {
                continue;
            };
            // A trait method declaration ends in `;` before any body.
            let Some(open) = src[args_end..].find(['{', ';']).map(|o| args_end + o) else {
                continue;
            };
            if bytes[open] == b';' {
                continue;
            }
            let Some(close) = matching(bytes, open, b'{', b'}') else { continue };
            let body = src[open..=close].to_string();
            let fields = &filters[&filter];
            let mut reads = destructured(&body, &filter, fields);
            for owner in aliases(&body, arg) {
                for field in fields {
                    if reads_field(&body, &owner, field) {
                        reads.insert(field.clone());
                    }
                }
            }
            functions.push(Function {
                backend,
                file: file.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                line: src[..at].matches('\n').count() + 1,
                name: name.to_string(),
                filter,
                body,
                reads,
            });
        }
    }
    // A function also reads what the functions it hands the filter to read.
    loop {
        let mut changed = false;
        for i in 0..functions.len() {
            let mut inherited = BTreeSet::new();
            for (j, other) in functions.iter().enumerate() {
                // A trait method often forwards to an inherent method of the
                // same name, so the name alone does not rule a callee out.
                if i != j
                    && other.filter == functions[i].filter
                    && calls(&functions[i].body, &other.name)
                {
                    inherited.extend(other.reads.iter().cloned());
                }
            }
            let before = functions[i].reads.len();
            functions[i].reads.extend(inherited);
            changed |= functions[i].reads.len() != before;
        }
        if !changed {
            break;
        }
    }
    functions
}

fn exempt(function: &Function, field: &str) -> bool {
    EXEMPT.iter().any(|(backend, name, filter, exempt_field, _)| {
        (*backend == "*" || *backend == function.backend)
            && *name == function.name
            && *filter == function.filter
            && *exempt_field == field
    })
}

#[test]
fn every_backend_query_reads_every_field_of_its_filter() {
    let filters = core_filters();
    assert!(
        filters.len() > 50,
        "filter_fields_applied: found only {} core filters; the struct shape moved, update the gate",
        filters.len()
    );

    let mut missing = Vec::new();
    let mut used_exemptions = BTreeSet::new();
    let mut checked = 0_usize;
    for backend in ["sqlite", "postgres"] {
        for function in backend_functions(backend, &filters) {
            checked += 1;
            let pages = function.body.contains("LIMIT") || function.reads.contains("limit");
            for field in &filters[&function.filter] {
                if function.reads.contains(field) || (PAGING.contains(&field.as_str()) && !pages) {
                    continue;
                }
                if exempt(&function, field) {
                    used_exemptions.insert((
                        function.backend,
                        function.name.clone(),
                        function.filter.clone(),
                        field.clone(),
                    ));
                    continue;
                }
                missing.push(format!(
                    "  {backend}/{}:{} {}({}) never reads `{field}`",
                    function.file, function.line, function.name, function.filter
                ));
            }
        }
    }
    assert!(
        checked > 300,
        "filter_fields_applied: found only {checked} functions taking a filter; the parser broke"
    );
    assert!(
        missing.is_empty(),
        "filter_fields_applied: {} filter field(s) are accepted and ignored:\n{}\n\
         Apply the field in the query (share one predicate builder between `list` and \
         `count`), or add it to EXEMPT with the reason.",
        missing.len(),
        missing.join("\n")
    );

    for (backend, name, filter, field, _) in EXEMPT {
        let live =
            ["sqlite", "postgres"].iter().filter(|b| *backend == "*" || *backend == **b).any(|b| {
                used_exemptions.contains(&(
                    *b,
                    name.to_string(),
                    filter.to_string(),
                    field.to_string(),
                ))
            });
        assert!(
            live,
            "filter_fields_applied: EXEMPT entry ({backend}, {name}, {filter}, {field}) is stale; remove it"
        );
    }
}
