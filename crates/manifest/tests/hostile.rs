//! Hostile manifests: oversized, deeply nested, malformed, huge strings. Each must be
//! refused with an error (or parsed) without panicking or exhausting the stack.

use dojo_manifest::{CargoManifest, MAX_MANIFEST, ManifestError, PackageJson};

fn small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(f)
        .unwrap()
        .join()
        .expect("parser panicked or overflowed")
}

#[test]
fn oversized_input_is_refused_before_parsing() {
    let toml = format!("[package]\nname = \"{}\"\n", "a".repeat(MAX_MANIFEST));
    assert!(matches!(
        CargoManifest::parse(&toml),
        Err(ManifestError::TooLarge { .. })
    ));
    let json = format!("{{\"name\": \"{}\"}}", "a".repeat(MAX_MANIFEST));
    assert!(matches!(
        PackageJson::parse(&json),
        Err(ManifestError::TooLarge { .. })
    ));
}

#[test]
fn huge_strings_under_the_limit_parse() {
    let name = "a".repeat(MAX_MANIFEST - 100);
    let m = CargoManifest::parse(&format!("[package]\nname = \"{name}\"\n")).unwrap();
    assert_eq!(m.package.unwrap().name.len(), name.len());
    let p = PackageJson::parse(&format!("{{\"name\": \"{name}\"}}")).unwrap();
    assert_eq!(p.name.unwrap().len(), name.len());
}

#[test]
fn deep_toml_nesting_is_refused() {
    let n = 200_000;
    let inputs = [
        format!("a = {}{}", "[".repeat(n), "]".repeat(n)),
        format!("a = {}1{}", "{b=".repeat(n / 4), "}".repeat(n / 4)),
        format!("{} = 1", vec!["a"; n / 2].join(".")),
        format!("[{}]", vec!["a"; n / 2].join(".")),
        format!("[package.metadata.{}]", vec!["x"; 1000].join(".")),
    ];
    for input in inputs {
        let r = small_stack(move || CargoManifest::parse(&input));
        assert!(matches!(r, Err(ManifestError::Syntax(_))), "{r:?}");
    }
}

#[test]
fn deep_json_nesting_is_refused() {
    for (open, close) in [("[", "]"), ("{\"a\":", "}")] {
        let input = format!(
            "{{\"x\": {}1{}}}",
            open.repeat(100_000),
            close.repeat(100_000)
        );
        let r = small_stack(move || PackageJson::parse(&input));
        assert!(matches!(r, Err(ManifestError::Syntax(_))), "{r:?}");
    }
}

#[test]
fn malformed_input_is_a_syntax_error() {
    let toml = [
        "[package",
        "[package]\nname = \"x",
        "[package]\nname = \"x\"\nname = \"y\"\n",
        "[package]\n[package]\n",
        "a = \"\\u{0}\"",
        "\u{0}",
        "= 1",
        "[dependencies]\nserde = { version = \"1\" ",
    ];
    for t in toml {
        assert!(
            matches!(CargoManifest::parse(t), Err(ManifestError::Syntax(_))),
            "{t:?}"
        );
    }
    let json = [
        "",
        "{",
        "{\"a\":}",
        "{'a': 1}",
        "{\"a\": 1,}",
        "nul",
        "{\"a\": \"\\ud800\"}",
    ];
    for j in json {
        assert!(
            matches!(PackageJson::parse(j), Err(ManifestError::Syntax(_))),
            "{j:?}"
        );
    }
}

#[test]
fn syntax_errors_carry_a_line_and_stay_short() {
    match CargoManifest::parse("\n\n[package]\nname = x\n") {
        Err(ManifestError::Syntax(m)) => {
            assert!(m.starts_with("line 4"), "{m}");
            assert!(m.len() < 400);
        }
        r => panic!("{r:?}"),
    }
    let long_key = format!("{} = ", "k".repeat(500_000));
    match CargoManifest::parse(&long_key) {
        Err(ManifestError::Syntax(m)) => assert!(m.len() < 400),
        r => panic!("{r:?}"),
    }
}

#[test]
fn many_entries_parse_linearly() {
    let mut t = String::from("[package]\nname = \"x\"\n[dependencies]\n");
    for i in 0..20_000 {
        t.push_str(&format!("d{i} = \"1\"\n"));
    }
    let started = std::time::Instant::now();
    let m = CargoManifest::parse(&t).unwrap();
    assert_eq!(m.dependencies.len(), 20_000);
    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn invalid_utf8_like_and_control_content() {
    for t in [
        "[package]\nname = \"\u{202e}x\"\n",
        "[package]\nname = \"\u{feff}\"\n",
    ] {
        assert!(CargoManifest::parse(t).is_ok());
    }
    assert!(CargoManifest::parse("[package]\nname = \"a\u{7}\"\n").is_err());
}
