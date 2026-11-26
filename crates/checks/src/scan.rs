/// What the checks need to know about one Rust source file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RustFacts {
    /// 1-based lines of each `allow`, `expect` or `warn` whose list names unsafe code (or
    /// its documentation lint), however the attribute is spread over lines.
    pub unsafe_allows: Vec<usize>,
    /// 1-based lines with an `unsafe` block or `unsafe impl` and no `SAFETY:` comment in the 3 lines above.
    pub unsafe_without_safety: Vec<usize>,
    /// Whether the file holds a test (`#[test]`, `#[cfg(test)]`, `#[tokio::test]` and
    /// similar) outside comments and string literals.
    pub has_tests: bool,
    /// The literal paths of `#[path = "..."]` attributes and `include!("...")` calls, as written.
    pub includes: Vec<String>,
}

const LINTS: [&str; 2] = ["unsafe_code", "clippy::undocumented_unsafe_blocks"];
const LEVELS: [&str; 3] = ["allow", "expect", "warn"];
const MAX_ARGS: usize = 4096;
const MAX_INCLUDES: usize = 256;

fn ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn has_word(hay: &str, word: &str) -> bool {
    let bytes = hay.as_bytes();
    let mut from = 0;
    while let Some(i) = hay[from..].find(word) {
        let start = from + i;
        let end = start + word.len();
        let before = start == 0 || !(ident(bytes[start - 1]) || bytes[start - 1] == b':');
        let after = end == bytes.len() || !ident(bytes[end]);
        if before && after {
            return true;
        }
        from = end;
    }
    false
}

/// The source with the contents of comments and string, byte-string and char literals
/// replaced by spaces; newlines, quotes and every byte offset are kept.
fn blank(source: &str) -> Vec<u8> {
    let src = source.as_bytes();
    let mut out = src.to_vec();
    let n = src.len();
    let clear = |out: &mut Vec<u8>, from: usize, to: usize| {
        for b in &mut out[from..to.min(n)] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    };
    let mut i = 0;
    while i < n {
        let b = src[i];
        let prev_ident = i > 0 && ident(src[i - 1]);
        if b == b'/' && src.get(i + 1) == Some(&b'/') {
            let end = src[i..]
                .iter()
                .position(|&c| c == b'\n')
                .map_or(n, |p| i + p);
            clear(&mut out, i, end);
            i = end;
        } else if b == b'/' && src.get(i + 1) == Some(&b'*') {
            let mut depth = 0usize;
            let mut j = i;
            while j < n {
                if src[j] == b'/' && src.get(j + 1) == Some(&b'*') {
                    depth += 1;
                    j += 2;
                } else if src[j] == b'*' && src.get(j + 1) == Some(&b'/') {
                    depth -= 1;
                    j += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    j += 1;
                }
            }
            clear(&mut out, i, j);
            i = j;
        } else if b == b'r'
            && (!prev_ident
                || (i > 0 && matches!(src[i - 1], b'b' | b'c') && (i < 2 || !ident(src[i - 2]))))
            && matches!(src.get(i + 1), Some(b'"' | b'#'))
        {
            let mut j = i + 1;
            while j < n && src[j] == b'#' {
                j += 1;
            }
            if j >= n || src[j] != b'"' {
                i += 1;
                continue;
            }
            let hashes = j - i - 1;
            let body = j + 1;
            let mut k = body;
            let close = loop {
                if k >= n {
                    break n;
                }
                if src[k] == b'"'
                    && src
                        .get(k + 1..k + 1 + hashes)
                        .is_some_and(|h| h.iter().all(|&c| c == b'#'))
                {
                    break k;
                }
                k += 1;
            };
            clear(&mut out, body, close);
            i = (close + 1 + hashes).min(n);
        } else if b == b'"' {
            let mut j = i + 1;
            while j < n && src[j] != b'"' {
                j += if src[j] == b'\\' { 2 } else { 1 };
            }
            clear(&mut out, i + 1, j);
            i = j + 1;
        } else if b == b'\'' {
            if src.get(i + 1) == Some(&b'\\') {
                let end = src[i + 2..]
                    .iter()
                    .take(12)
                    .position(|&c| c == b'\'')
                    .map(|p| i + 2 + p);
                if let Some(end) = end {
                    clear(&mut out, i + 1, end);
                    i = end + 1;
                    continue;
                }
                i += 1;
            } else {
                let width = source[i + 1..].chars().next().map_or(0, char::len_utf8);
                if width > 0 && src.get(i + 1 + width) == Some(&b'\'') {
                    clear(&mut out, i + 1, i + 1 + width);
                    i += 2 + width;
                } else {
                    i += 1;
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

fn words<'a>(code: &'a [u8], word: &'a str) -> impl Iterator<Item = usize> + 'a {
    let w = word.as_bytes();
    let mut from = 0;
    std::iter::from_fn(move || {
        while from + w.len() <= code.len() {
            let i = from + code[from..].windows(w.len()).position(|x| x == w)?;
            from = i + w.len();
            let before = i == 0 || !ident(code[i - 1]);
            let after = i + w.len() == code.len() || !ident(code[i + w.len()]);
            if before && after {
                return Some(i);
            }
        }
        None
    })
}

fn skip_ws(code: &[u8], mut i: usize) -> usize {
    while i < code.len() && code[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn lint_list(code: &[u8], open: usize) -> (String, usize) {
    let mut depth = 0usize;
    let mut out = String::new();
    let end = (open + MAX_ARGS).min(code.len());
    for (i, &b) in code[open..end].iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return (out, open + i);
                }
            }
            _ => {}
        }
        if !b.is_ascii_whitespace() {
            out.push(b as char);
        }
    }
    (out, end)
}

fn path_attribute(code: &[u8], at: usize) -> bool {
    let Some(p) = code[..at].iter().rposition(|b| !b.is_ascii_whitespace()) else {
        return false;
    };
    match code[p] {
        b'[' => {
            let head = &code[..p];
            head.ends_with(b"#") || head.ends_with(b"#!")
        }
        b',' => {
            let from = p.saturating_sub(256);
            let window = &code[from..p];
            let Some(c) = window.windows(9).rposition(|w| w == b"cfg_attr(") else {
                return false;
            };
            let inside = &window[c + 9..];
            let opens = inside.iter().filter(|&&b| b == b'(').count();
            let closes = inside.iter().filter(|&&b| b == b')').count();
            opens == closes && !inside.contains(&b']')
        }
        _ => false,
    }
}

fn literal_at(source: &str, code: &[u8], mut i: usize) -> Option<String> {
    if code.get(i) == Some(&b'r') {
        i += 1;
        while code.get(i) == Some(&b'#') {
            i += 1;
        }
    }
    if code.get(i) != Some(&b'"') {
        return None;
    }
    let end = i + 1 + code[i + 1..].iter().position(|&c| c == b'"')?;
    source.get(i + 1..end).map(str::to_owned)
}

/// Scans a Rust source file; linear in its length, never fails.
pub fn scan(source: &str) -> RustFacts {
    let code = blank(source);
    let line_of = {
        let mut starts = vec![0usize];
        starts.extend(
            code.iter()
                .enumerate()
                .filter(|(_, b)| **b == b'\n')
                .map(|(i, _)| i + 1),
        );
        move |pos: usize| starts.partition_point(|&s| s <= pos)
    };
    let mut facts = RustFacts::default();
    let mut allows = std::collections::BTreeSet::new();
    for level in LEVELS {
        let mut scanned_to = 0;
        for at in words(&code, level) {
            if at < scanned_to {
                continue;
            }
            let open = skip_ws(&code, at + level.len());
            if code.get(open) != Some(&b'(') {
                continue;
            }
            let (list, end) = lint_list(&code, open);
            scanned_to = end;
            if LINTS.iter().any(|l| has_word(&list, l)) {
                allows.insert(line_of(at));
            }
        }
    }
    facts.unsafe_allows = allows.into_iter().collect();

    let lines: Vec<&str> = source.lines().collect();
    let mut sites = std::collections::BTreeSet::new();
    for at in words(&code, "unsafe") {
        let next = skip_ws(&code, at + "unsafe".len());
        let rest = &code[next..];
        let opens = rest.first() == Some(&b'{')
            || (rest.starts_with(b"impl") && rest.get(4).is_none_or(|b| !ident(*b)));
        if opens {
            sites.insert(line_of(at));
        }
    }
    for line in sites {
        let i = line - 1;
        let documented = lines
            .get(i.saturating_sub(3)..=i.min(lines.len().saturating_sub(1)))
            .is_some_and(|ls| ls.iter().any(|l| l.contains("SAFETY:")));
        if !documented {
            facts.unsafe_without_safety.push(line);
        }
    }

    let has = |needle: &[u8]| code.windows(needle.len()).any(|w| w == needle);
    facts.has_tests = has(b"#[test]") || has(b"#[cfg(test)]") || has(b"::test]");

    for at in words(&code, "path") {
        if facts.includes.len() >= MAX_INCLUDES {
            break;
        }
        if !path_attribute(&code, at) {
            continue;
        }
        let eq = skip_ws(&code, at + 4);
        if code.get(eq) != Some(&b'=') {
            continue;
        }
        if let Some(lit) = literal_at(source, &code, skip_ws(&code, eq + 1)) {
            facts.includes.push(lit);
        }
    }
    for at in words(&code, "include") {
        if facts.includes.len() >= MAX_INCLUDES {
            break;
        }
        let bang = skip_ws(&code, at + 7);
        if code.get(bang) != Some(&b'!') {
            continue;
        }
        let open = skip_ws(&code, bang + 1);
        if !matches!(code.get(open), Some(b'(' | b'[' | b'{')) {
            continue;
        }
        if let Some(lit) = literal_at(source, &code, skip_ws(&code, open + 1)) {
            facts.includes.push(lit);
        }
    }
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attr(level: &str, lint: &str) -> String {
        format!("#![{level}({lint})]")
    }

    #[test]
    fn finds_unsafe_allows() {
        for level in ["allow", "expect", "warn"] {
            for lint in LINTS {
                let src = format!("//! doc\n{}\nfn main() {{}}\n", attr(level, lint));
                assert_eq!(scan(&src).unsafe_allows, [2], "{level} {lint}");
            }
        }
        let mixed = format!("#[{}(dead_code, {})]\n", "allow", LINTS[0]);
        assert_eq!(scan(&mixed).unsafe_allows, [1]);
    }

    #[test]
    fn ignores_lookalikes() {
        for src in [
            format!("#![deny({})]", LINTS[0]),
            format!("#![forbid({})]", LINTS[0]),
            format!("#![allow({}_extra)]", LINTS[0]),
            format!("#![allow(not_{})]", LINTS[0]),
            format!("disallow({})", LINTS[0]),
            "#![allow(dead_code)]".to_owned(),
        ] {
            assert!(scan(&src).unsafe_allows.is_empty(), "{src}");
        }
    }

    #[test]
    fn unsafe_blocks_need_safety() {
        let kw = "unsafe";
        let bare = format!("fn f() {{\n    let x = {kw} {{ g() }};\n}}\n");
        assert_eq!(scan(&bare).unsafe_without_safety, [2]);
        let documented = format!(
            "fn f() {{\n    // SAFETY: g has no preconditions.\n    let x = {kw} {{ g() }};\n}}\n"
        );
        assert!(scan(&documented).unsafe_without_safety.is_empty());
        let far = format!("// SAFETY: too far\n\n\n\n{kw} {{ g() }}\n");
        assert_eq!(scan(&far).unsafe_without_safety, [5]);
        let imp = format!("{kw} impl Send for X {{}}\n");
        assert_eq!(scan(&imp).unsafe_without_safety, [1]);
        for fine in [
            format!("{kw} fn f() {{}}"),
            format!("// {kw} {{ in a comment }}"),
            format!("let {kw}_thing = 1; {{}}"),
            format!("{kw} extern \"C\" {{}}"),
            format!("{kw} impls"),
        ] {
            assert!(scan(&fine).unsafe_without_safety.is_empty(), "{fine}");
        }
    }

    #[test]
    fn finds_tests() {
        assert!(scan("#[cfg(test)]\nmod tests {}\n").has_tests);
        assert!(scan("#[test]\nfn t() {}\n").has_tests);
        assert!(scan("#[tokio::test]\nasync fn t() {}\n").has_tests);
        assert!(!scan("fn main() {}\n").has_tests);
    }

    #[test]
    fn finds_path_and_include_targets() {
        let src = "#[path = \"a.rs\"]\nmod a;\n#[cfg_attr(unix, path = r\"b.inc\")]\nmod b;\ninclude!(\"c.txt\");\n#[utoipa::path(get, path = \"/v1\")]\nfn h() {}\nlet path = \"d\";\n// #[path = \"e.rs\"]\nconst S: &str = \"include!(\\\"f\\\")\";\n";
        assert_eq!(scan(src).includes, ["a.rs", "b.inc", "c.txt"]);
    }

    #[test]
    fn comments_and_literals_are_blanked() {
        let kw = "unsafe";
        let src = format!(
            "let c = '\\''; let l: &'a str = r#\"{kw} {{\"#; /* /* {kw} {{ */ */ let b = b'{{';\nlet x = {kw}\n{{ g() }};\n"
        );
        assert_eq!(scan(&src).unsafe_without_safety, [2]);
        let nested = format!(
            "#![{}(\n  dead_code,\n  // note\n  {})]\n",
            "allow", LINTS[0]
        );
        assert_eq!(scan(&nested).unsafe_allows, [1]);
        assert!(!scan("// #[test]\nconst T: &str = \"#[cfg(test)]\";\n").has_tests);
    }

    #[test]
    fn hostile_input_is_linear() {
        let long = "allow(".repeat(200_000);
        assert!(scan(&long).unsafe_allows.is_empty());
        let kw = "unsafe ".repeat(200_000);
        let _ = scan(&kw);
        assert!(scan("\u{0}\u{feff}é").unsafe_allows.is_empty());
        let _ = scan(&"cfg_attr(, path = \"x\"".repeat(50_000));
        let _ = scan(&"r#\"".repeat(50_000));
        let _ = scan(&"/*".repeat(100_000));
        let _ = scan(&"'\\".repeat(100_000));
    }
}
