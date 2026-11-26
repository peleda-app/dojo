//! package.json parsing.

use dojo_manifest::{ManifestError, NpmDepKind, NpmSpec, PackageJson};

#[test]
fn full_package() {
    let p = PackageJson::parse(
        r#"{
  "name": "@peleda-app/ui",
  "private": true,
  "license": "UNLICENSED",
  "workspaces": ["packages/*"],
  "dependencies": { "react": "^19.0.0", "@peleda-app/tokens": "link:../tinginys/packages/tokens" },
  "devDependencies": { "kit": "file:../../kit", "local": "workspace:*" },
  "peerDependencies": { "react-dom": "^19" },
  "optionalDependencies": { "fsevents": "2" },
  "scripts": { "build": "vite build" }
}"#,
    )
    .unwrap();
    assert_eq!(p.name.as_deref(), Some("@peleda-app/ui"));
    assert_eq!(p.private, Some(true));
    assert_eq!(p.license.as_deref(), Some("UNLICENSED"));
    assert_eq!(p.workspaces, ["packages/*"]);
    assert_eq!(p.dependencies.len(), 6);
    let by = |n: &str| p.dependencies.iter().find(|d| d.name == n).unwrap();
    assert_eq!(by("react").spec, NpmSpec::Other("^19.0.0".into()));
    assert_eq!(
        by("@peleda-app/tokens").spec,
        NpmSpec::Link("../tinginys/packages/tokens".into())
    );
    assert_eq!(
        by("@peleda-app/tokens").spec.local_path(),
        Some("../tinginys/packages/tokens")
    );
    assert_eq!(by("kit").spec, NpmSpec::File("../../kit".into()));
    assert_eq!(by("kit").kind, NpmDepKind::Dev);
    assert_eq!(by("local").spec, NpmSpec::Workspace("*".into()));
    assert_eq!(by("local").spec.local_path(), None);
    assert_eq!(by("react-dom").kind, NpmDepKind::Peer);
    assert_eq!(by("fsevents").kind, NpmDepKind::Optional);
}

#[test]
fn minimal_and_legacy_forms() {
    let p = PackageJson::parse("{}").unwrap();
    assert_eq!(p, PackageJson::default());
    let legacy = PackageJson::parse(
        r#"{"license": {"type": "MIT", "url": "x"}, "workspaces": {"packages": ["a"]}, "private": null}"#,
    )
    .unwrap();
    assert_eq!(legacy.license.as_deref(), Some("MIT"));
    assert_eq!(legacy.workspaces, ["a"]);
    assert_eq!(legacy.private, None);
}

#[test]
fn wrong_shapes_are_invalid() {
    let cases = [
        ("[]", ""),
        ("\"x\"", ""),
        (r#"{"name": 1}"#, "name"),
        (r#"{"private": "yes"}"#, "private"),
        (r#"{"license": 1}"#, "license"),
        (r#"{"license": {"url": "x"}}"#, "license.type"),
        (r#"{"workspaces": "a"}"#, "workspaces"),
        (r#"{"workspaces": [1]}"#, "workspaces"),
        (
            r#"{"workspaces": {"packages": "a"}}"#,
            "workspaces.packages",
        ),
        (r#"{"dependencies": []}"#, "dependencies"),
        (r#"{"dependencies": {"a": 1}}"#, "dependencies.a"),
        (
            r#"{"devDependencies": {"a": {"version": "1"}}}"#,
            "devDependencies.a",
        ),
    ];
    for (input, field) in cases {
        match PackageJson::parse(input) {
            Err(ManifestError::Invalid { field: f, .. }) => assert_eq!(f, field, "{input}"),
            r => panic!("{input}: {r:?}"),
        }
    }
}
