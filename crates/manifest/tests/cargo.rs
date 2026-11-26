//! Cargo.toml parsing.

use dojo_manifest::{CargoManifest, DepKind, Inheritable, Kind, Lints, ManifestError, Publish};

const MEMBER: &str = r#"
[package]
name = "dojo-repo-fs"
version.workspace = true
license.workspace = true
publish.workspace = true

[package.metadata.dojo]
kind = "implementation"
implements = "dojo-repo"

[lib]
path = "src/lib.rs"

[[bin]]
name = "tool"
path = "src/bin/tool.rs"

[features]
default = []
testing = ["dep:proptest"]

[dependencies]
dojo-repo.workspace = true
serde = { version = "1", features = ["derive"], default-features = false }
anyhow = "1"
renamed = { package = "real-name", git = "https://github.com/peleda-app/pellet", optional = true }
sibling = { path = "../../../rowboat/skein/crates/core" }

[target.'cfg(unix)'.dependencies]
rustix = { workspace = true, features = ["fs"] }

[dev-dependencies]
dojo-repo = { workspace = true, features = ["testing"] }

[build-dependencies]
cc = "1"

[lints]
workspace = true
"#;

#[test]
fn member_manifest() {
    let m = CargoManifest::parse(MEMBER).unwrap();
    let p = m.package.as_ref().unwrap();
    assert_eq!(p.name, "dojo-repo-fs");
    assert!(p.license.is_workspace());
    assert!(p.publish.is_workspace());
    assert_eq!(p.license_file, Inheritable::Absent);
    assert_eq!(p.dojo.kind, Some(Kind::Implementation));
    assert_eq!(p.dojo.implements.as_deref(), Some("dojo-repo"));
    assert_eq!(m.lib.as_ref().unwrap().path.as_deref(), Some("src/lib.rs"));
    assert_eq!(m.bins.len(), 1);
    assert_eq!(m.bins[0].name.as_deref(), Some("tool"));
    assert_eq!(m.lints, Lints::Workspace);
    assert!(m.has_feature("testing"));
    assert_eq!(m.features["testing"], ["dep:proptest"]);
    assert!(m.workspace.is_none());

    let normal: Vec<_> = m.deps(DepKind::Normal).collect();
    assert_eq!(normal.len(), 6);
    let by = |n: &str| normal.iter().find(|d| d.name == n).unwrap();
    assert!(by("dojo-repo").workspace);
    assert!(!by("dojo-repo").is_inline_registry());
    let serde = by("serde");
    assert_eq!(serde.version.as_deref(), Some("1"));
    assert_eq!(serde.features, ["derive"]);
    assert_eq!(serde.default_features, Some(false));
    assert!(serde.is_inline_registry());
    assert_eq!(by("anyhow").version.as_deref(), Some("1"));
    let renamed = by("renamed");
    assert_eq!(renamed.crate_name(), "real-name");
    assert!(renamed.optional);
    assert_eq!(
        renamed.git.as_deref(),
        Some("https://github.com/peleda-app/pellet")
    );
    assert_eq!(
        by("sibling").path.as_deref(),
        Some("../../../rowboat/skein/crates/core")
    );
    let rustix = by("rustix");
    assert_eq!(rustix.target.as_deref(), Some("cfg(unix)"));
    assert!(rustix.workspace);

    let dev: Vec<_> = m.deps(DepKind::Dev).collect();
    assert_eq!(dev.len(), 1);
    assert_eq!(dev[0].features, ["testing"]);
    assert_eq!(m.deps(DepKind::Build).count(), 1);
}

const ROOT: &str = r#"
[workspace]
resolver = "3"
members = ["crates/*", "apps/dojo"]
exclude = ["fuzz"]

[workspace.package]
license = "MIT OR Apache-2.0"
publish = false

[workspace.dependencies]
dojo-model = { path = "crates/model" }
serde = { version = "1", features = ["derive"] }
thiserror = "2"

[workspace.lints.rust]
unsafe_code = "forbid"
missing_docs = "warn"

[workspace.lints.clippy]
all = { level = "warn", priority = -1 }
"#;

#[test]
fn virtual_root() {
    let m = CargoManifest::parse(ROOT).unwrap();
    assert!(m.package.is_none());
    assert_eq!(m.lints, Lints::Absent);
    let ws = m.workspace.unwrap();
    assert_eq!(ws.members, ["crates/*", "apps/dojo"]);
    assert_eq!(ws.exclude, ["fuzz"]);
    assert_eq!(ws.package.license.as_deref(), Some("MIT OR Apache-2.0"));
    assert_eq!(ws.package.publish, Some(Publish::Forbidden));
    assert_eq!(ws.dependencies.len(), 3);
    assert_eq!(ws.dependencies[0].path.as_deref(), Some("crates/model"));
    assert_eq!(ws.lints_rust["unsafe_code"], "forbid");
    assert_eq!(ws.lints_rust["missing_docs"], "warn");
    assert_eq!(ws.lints_clippy["all"], "warn");
}

#[test]
fn package_and_workspace_in_one() {
    let m = CargoManifest::parse(
        "[package]\nname = \"x\"\nlicense = \"PolyForm-Noncommercial-1.0.0\"\npublish = [\"internal\"]\n[workspace]\n[lints.rust]\nunsafe_code = \"allow\"\n",
    )
    .unwrap();
    let p = m.package.unwrap();
    assert_eq!(
        p.license.value().map(String::as_str),
        Some("PolyForm-Noncommercial-1.0.0")
    );
    assert_eq!(
        p.publish,
        Inheritable::Value(Publish::Registries(vec!["internal".into()]))
    );
    assert_eq!(p.dojo.kind, None);
    assert_eq!(m.lints, Lints::Local);
    assert!(m.workspace.unwrap().members.is_empty());
}

#[test]
fn publish_forms() {
    let parse = |v: &str| {
        CargoManifest::parse(&format!("[package]\nname = \"x\"\npublish = {v}\n"))
            .unwrap()
            .package
            .unwrap()
            .publish
    };
    assert_eq!(parse("true"), Inheritable::Value(Publish::Allowed));
    assert_eq!(parse("false"), Inheritable::Value(Publish::Forbidden));
    assert_eq!(parse("[]"), Inheritable::Value(Publish::Forbidden));
    assert_eq!(parse("{ workspace = true }"), Inheritable::Workspace);
}

#[test]
fn every_kind() {
    for k in [
        "contract",
        "implementation",
        "library",
        "app",
        "test",
        "fuzz",
    ] {
        let m = CargoManifest::parse(&format!(
            "[package]\nname = \"x\"\n[package.metadata.dojo]\nkind = \"{k}\"\n"
        ))
        .unwrap();
        assert_eq!(m.package.unwrap().dojo.kind.unwrap().as_str(), k);
    }
}

#[test]
fn wrong_shapes_are_invalid() {
    let cases = [
        ("[package]\nversion = \"1\"\n", "package.name"),
        ("[package]\nname = 5\n", "package.name"),
        ("[package]\nname = \"x\"\nlicense = 1\n", "package.license"),
        (
            "[package]\nname = \"x\"\nlicense = { workspace = false }\n",
            "package.license",
        ),
        (
            "[package]\nname = \"x\"\npublish = \"no\"\n",
            "package.publish",
        ),
        (
            "[package]\nname = \"x\"\npublish = [1]\n",
            "package.publish",
        ),
        (
            "[package]\nname = \"x\"\n[package.metadata.dojo]\nkind = \"service\"\n",
            "package.metadata.dojo.kind",
        ),
        (
            "[package]\nname = \"x\"\n[package.metadata]\ndojo = 1\n",
            "package.metadata.dojo",
        ),
        ("package = 1\n", "package"),
        ("[dependencies]\nserde = 1\n", "dependencies.serde"),
        (
            "[dependencies]\nserde = { features = \"derive\" }\n",
            "dependencies.serde.features",
        ),
        (
            "[dependencies]\nserde = { path = 1 }\n",
            "dependencies.serde.path",
        ),
        ("dependencies = []\n", "dependencies"),
        ("[target]\nx = 1\n", "target.x"),
        ("[features]\na = \"b\"\n", "features.a"),
        ("bin = 1\n", "bin"),
        ("bin = [1]\n", "bin"),
        ("[workspace]\nmembers = \"crates/*\"\n", "workspace.members"),
        (
            "[workspace.lints.rust]\nunsafe_code = 1\n",
            "workspace.lints.rust.unsafe_code",
        ),
        (
            "[workspace.lints.rust]\nunsafe_code = { priority = 1 }\n",
            "workspace.lints.rust.unsafe_code",
        ),
        (
            "[workspace.package]\npublish = 1\n",
            "workspace.package.publish",
        ),
    ];
    for (input, field) in cases {
        match CargoManifest::parse(input) {
            Err(ManifestError::Invalid { field: f, .. }) => assert_eq!(f, field, "{input}"),
            r => panic!("{input}: {r:?}"),
        }
    }
}
