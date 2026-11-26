use super::*;

fn at(r: &Report, id: CheckId, path: &str) -> bool {
    r.findings
        .iter()
        .any(|f| f.check == id && f.path.as_deref() == Some(path))
}

#[test]
fn npm_package_outside_workspaces_is_checked() {
    let standalone = with(
        nc_repo(),
        &[(
            "apps/docs/package.json",
            Some(r#"{"license":"MIT","dependencies":{"y":"file:../../../priv/apps/ui"}}"#),
        )],
    );
    let r = run_nc(&standalone);
    assert!(
        at(&r, CheckId::LIC_MANIFEST, "apps/docs/package.json"),
        "{:#?}",
        r.findings
    );
    assert!(at(&r, CheckId::DEP_DIRECTION, "apps/docs/package.json"));
    assert!(at(&r, CheckId::MOD_DOCS, "apps/docs/docs/README.md"));

    let beside_workspaces = with(
        good(),
        &[
            (
                "package.json",
                Some(r#"{"license":"MIT OR Apache-2.0","workspaces":["packages/*"]}"#),
            ),
            ("docs/README.md", Some("x")),
            (
                "packages/ui/package.json",
                Some(r#"{"license":"MIT OR Apache-2.0"}"#),
            ),
            ("packages/ui/docs/README.md", Some("x")),
            ("site/package.json", Some(r#"{"license":"ISC"}"#)),
            ("site/docs/README.md", Some("x")),
        ],
    );
    let r = check(&beside_workspaces);
    assert_only(&r, CheckId::LIC_MANIFEST);
    assert!(at(&r, CheckId::LIC_MANIFEST, "site/package.json"));
}

#[test]
fn fuzz_workspace_and_patches_are_dependency_checked() {
    let fuzz = with(
        nc_repo(),
        &[(
            "fuzz/Cargo.toml",
            Some(
                "[package]\nname = \"good-fuzz\"\npublish = true\nlicense = \"MIT\"\n[workspace]\n[dependencies]\ncore = { path = \"../../priv/crates/core\" }\n[lints.rust]\nunsafe_code = \"forbid\"\n",
            ),
        )],
    );
    let r = run_nc(&fuzz);
    assert!(
        at(&r, CheckId::DEP_DIRECTION, "fuzz/Cargo.toml"),
        "{:#?}",
        r.findings
    );
    assert!(at(&r, CheckId::LIC_PUBLISH, "fuzz/Cargo.toml"));
    assert!(at(&r, CheckId::LIC_MANIFEST, "fuzz/Cargo.toml"));

    let patch = swap(
        &nc_repo(),
        "Cargo.toml",
        "[workspace.lints.rust]",
        "[patch.crates-io]\nevil = { path = \"../priv/crates/core\" }\n\n[workspace.lints.rust]",
    );
    assert_only(&run_nc(&patch), CheckId::DEP_DIRECTION);
    let replace = swap(
        &nc_repo(),
        "Cargo.toml",
        "[workspace.lints.rust]",
        "[replace]\n\"evil:1.0.0\" = { git = \"https://github.com/peleda-app/priv\" }\n\n[workspace.lints.rust]",
    );
    assert_only(&run_nc(&replace), CheckId::DEP_DIRECTION);
}

#[test]
fn package_name_links_are_visible() {
    let link = |files: Files| {
        with(
            files,
            &[
                (
                    "package.json",
                    Some(
                        r#"{"license":"PolyForm-Noncommercial-1.0.0","private":true,"dependencies":{"@peleda-app/app-ui":"link:@peleda-app/app-ui"}}"#,
                    ),
                ),
                ("docs/README.md", Some("x")),
            ],
        )
    };
    assert_only(&run_nc(&link(nc_repo())), CheckId::DEP_UNKNOWN);
    let private = swap(
        &link(private_repo()),
        "package.json",
        r#""license":"PolyForm-Noncommercial-1.0.0","#,
        "",
    );
    assert!(
        run_private(&private).findings.is_empty(),
        "{:#?}",
        run_private(&private).findings
    );
    let relative = swap(
        &link(nc_repo()),
        "package.json",
        "link:@peleda-app/app-ui",
        "link:./vendor/ui",
    );
    assert!(run_nc(&relative).findings.is_empty());
}

#[test]
fn multi_line_and_spaced_allow_attributes_are_found() {
    let kw = "unsafe_code";
    for src in [
        format!("#![allow(\n    clippy::all,\n    {kw}\n)]\n"),
        format!("#![allow ({kw})]\n"),
        format!("#![cfg_attr(unix, allow(\n    dead_code, /* x */ {kw}))]\n"),
        format!("#![allow(clippy :: {})]\n", "undocumented_unsafe_blocks"),
    ] {
        let r = check(&with(good(), &[("crates/store/src/multi.rs", Some(&src))]));
        assert_only(&r, CheckId::SEC_UNSAFE);
    }
}

#[test]
fn target_directories_are_skipped_only_as_build_output() {
    let attr = format!("#![{}({})]\n", "allow", "unsafe_code");
    let r = check(&with(
        good(),
        &[("crates/store/src/target/mod.rs", Some(&attr))],
    ));
    assert_only(&r, CheckId::SEC_UNSAFE);
    let build = with(
        good(),
        &[
            ("crates/store/target/debug/x.rs", Some(&attr)),
            ("target/x.rs", Some(&attr)),
        ],
    );
    assert!(check(&build).findings.is_empty());

    let tools = swap(
        &good(),
        "Cargo.toml",
        "\"apps/*\"",
        "\"apps/*\", \"tools/target\"",
    );
    let tools = with(
        tools,
        &[
            (
                "tools/target/Cargo.toml",
                Some(
                    "[package]\nname = \"target\"\nlicense.workspace = true\npublish.workspace = true\n[package.metadata.dojo]\nkind = \"app\"\n[lints]\nworkspace = true\n",
                ),
            ),
            ("tools/target/src/main.rs", Some("fn main() {}\n")),
            ("tools/target/docs/README.md", Some("x")),
        ],
    );
    assert!(
        check(&tools).findings.is_empty(),
        "{:#?}",
        check(&tools).findings
    );
}

#[test]
fn tier_mismatch_keeps_tier_checks_and_cannot_be_excused() {
    let files = with(
        nc_repo(),
        &[
            ("CLA.md", None),
            (
                "dojo.toml",
                Some(
                    "[repo]\nname = \"nc\"\ntier = \"open\"\n[[allow]]\ncheck = \"CFG-INVALID\"\npath = \"dojo.toml\"\nreason = \"r\"\n",
                ),
            ),
        ],
    );
    let r = run_nc(&files);
    assert!(has(&r, CheckId::CFG_INVALID), "{:#?}", r.findings);
    assert!(has(&r, CheckId::LIC_CLA));
    assert!(r.has_errors());
}

#[test]
fn root_package_tests_ignore_members() {
    let files = with(
        good(),
        &[
            (
                "Cargo.toml",
                Some(&format!(
                    "{}\n[package]\nname = \"good\"\nlicense.workspace = true\npublish.workspace = true\n[package.metadata.dojo]\nkind = \"library\"\n[lints]\nworkspace = true\n",
                    good()["Cargo.toml"]
                )),
            ),
            ("src/lib.rs", Some("pub fn f() {}\n")),
            ("docs/README.md", Some("x")),
        ],
    );
    let r = check(&files);
    assert_only(&r, CheckId::TEST_PRESENT);
    assert!(at(&r, CheckId::TEST_PRESENT, "Cargo.toml"));
}

#[test]
fn crates_outside_members_must_forbid_unsafe() {
    let vendor = with(
        swap(
            &good(),
            "crates/store-mem/Cargo.toml",
            "good-store.workspace = true\n",
            "good-store.workspace = true\nevil = { path = \"../../vendor/evil\" }\n",
        ),
        &[
            (
                "vendor/evil/Cargo.toml",
                Some("[package]\nname = \"evil\"\nlicense = \"MIT OR Apache-2.0\"\n"),
            ),
            ("vendor/evil/src/lib.rs", Some("pub fn peek() {}\n")),
        ],
    );
    let r = check(&vendor);
    assert_only(&r, CheckId::MOD_LINTS);
    assert!(at(&r, CheckId::MOD_LINTS, "vendor/evil/Cargo.toml"));
    let fixed = swap(
        &vendor,
        "vendor/evil/Cargo.toml",
        "MIT OR Apache-2.0\"\n",
        "MIT OR Apache-2.0\"\n[lints.rust]\nunsafe_code = \"forbid\"\n",
    );
    assert!(
        check(&fixed).findings.is_empty(),
        "{:#?}",
        check(&fixed).findings
    );

    let fuzz = swap(
        &good(),
        "fuzz/Cargo.toml",
        "[lints.rust]\nunsafe_code = \"forbid\"\n",
        "",
    );
    assert_only(&check(&fuzz), CheckId::MOD_LINTS);
}

#[test]
fn dependency_bypasses_are_reported() {
    let sym = repo(
        "good",
        &swap(
            &good(),
            "crates/store-mem/Cargo.toml",
            "good-store.workspace = true\n",
            "good-store.workspace = true\nprivy = { path = \"../../sib/crates/x\" }\n",
        ),
    )
    .with_symlink("sib", "../priv");
    let r = run(&sym, &registry(), &ASSETS);
    assert_only(&r, CheckId::DEP_UNKNOWN);

    for url in [
        "ssh://git@ssh.github.com:443/peleda-app/nc.git",
        "https://github.com:443/peleda-app/nc",
        "https://www.github.com//peleda-app/nc",
    ] {
        let git = swap(
            &good(),
            "crates/store-mem/Cargo.toml",
            "good-store.workspace = true\n",
            &format!("good-store.workspace = true\nx = {{ git = \"{url}\" }}\n"),
        );
        assert_only(&check(&git), CheckId::DEP_DIRECTION);
    }

    for spec in [
        "../nc/ui",
        "portal:../nc/ui",
        "github:peleda-app/nc",
        "git+ssh://git@github.com/peleda-app/nc.git",
        "peleda-app/nc",
    ] {
        let npm = with(
            good(),
            &[
                (
                    "package.json",
                    Some(&format!(
                        r#"{{"license":"MIT OR Apache-2.0","dependencies":{{"a":"{spec}"}}}}"#
                    )),
                ),
                ("docs/README.md", Some("x")),
            ],
        );
        assert_only(&check(&npm), CheckId::DEP_DIRECTION);
    }
}

#[test]
fn path_and_include_targets_are_scanned() {
    let attr = format!("#![{}({})]\n", "allow", "unsafe_code");
    let lib = "pub trait Store {}\n#[path = \"evil.inc\"]\nmod evil;\n#[cfg(test)]\nmod tests {}\n";
    let r = check(&with(
        good(),
        &[
            ("crates/store/src/lib.rs", Some(lib)),
            ("crates/store/src/evil.inc", Some(&attr)),
        ],
    ));
    assert_only(&r, CheckId::SEC_UNSAFE);
    assert!(at(&r, CheckId::SEC_UNSAFE, "crates/store/src/evil.inc"));

    let unreadable =
        "pub trait Store {}\n#[path = \"a\\\\b.rs\"]\nmod m;\n#[cfg(test)]\nmod tests {}\n";
    let r = check(&with(
        good(),
        &[("crates/store/src/lib.rs", Some(unreadable))],
    ));
    assert_only(&r, CheckId::REPO_READ);

    let inc = "pub trait Store {}\ninclude!(\"gen.txt\");\n#[cfg(test)]\nmod tests {}\n";
    let r = check(&with(
        good(),
        &[
            ("crates/store/src/lib.rs", Some(inc)),
            ("crates/store/src/gen.txt", Some(&attr)),
        ],
    ));
    assert_only(&r, CheckId::SEC_UNSAFE);
}

#[test]
fn cargo_config_rustflags_cannot_lower_lints() {
    for config in [
        "[build]\nrustflags = [\"--cap-lints=allow\"]\n",
        "[target.'cfg(unix)']\nrustflags = [\"-A\", \"unsafe_code\"]\n",
        "[build]\nrustflags = \"--cap-lints warn\"\n",
    ] {
        let r = check(&with(good(), &[(".cargo/config.toml", Some(config))]));
        assert_only(&r, CheckId::MOD_LINTS);
        let r = check(&with(
            good(),
            &[("crates/store/.cargo/config", Some(config))],
        ));
        assert_only(&r, CheckId::MOD_LINTS);
    }
    let fine = with(
        good(),
        &[(
            ".cargo/config.toml",
            Some("[build]\nrustflags = [\"-Ctarget-cpu=native\"]\n"),
        )],
    );
    assert!(check(&fine).findings.is_empty());
    let broken = with(good(), &[(".cargo/config.toml", Some("[build\n"))]);
    assert_only(&check(&broken), CheckId::MOD_MANIFEST);
}

#[test]
fn unsafe_detection_is_not_fooled_by_layout() {
    let attr = format!("#![{}({})]\n", "allow", "unsafe_code");
    let kw = "unsafe";
    let listed = |src: &str| {
        with(
            good(),
            &[
                ("crates/store/src/ffi.rs", Some(src)),
                ("unsafe-allowlist.txt", Some("crates/store/src/ffi.rs\n")),
                (
                    "Cargo.toml",
                    Some(&good()["Cargo.toml"].replace("\"forbid\"", "\"deny\"")),
                ),
            ],
        )
    };
    for body in [
        format!("fn f(out: &mut u8) {{\n    *out = {kw} {{ g() }};\n}}\n"),
        format!("fn f() {{\n    /**/ {kw} {{ g() }}\n}}\n"),
        format!("fn f() {{\n    let x = {kw}\n    {{ g() }};\n}}\n"),
        format!("fn f() {{\n    let s = \"//\"; {kw} {{ g() }}\n}}\n"),
    ] {
        let r = check(&listed(&format!("{attr}{body}")));
        assert_only(&r, CheckId::SEC_UNSAFE);
    }
    let fake = with(
        good(),
        &[(
            "crates/store/src/lib.rs",
            Some("pub trait Store {}\n// #[test]\nconst S: &str = \"#[cfg(test)]\";\n"),
        )],
    );
    assert_only(&check(&fake), CheckId::TEST_PRESENT);
}

#[test]
fn deny_needs_a_listed_file_and_missing_docs_is_required() {
    let deny = swap(
        &good(),
        "Cargo.toml",
        "unsafe_code = \"forbid\"",
        "unsafe_code = \"deny\"",
    );
    let empty_list = with(deny.clone(), &[("unsafe-allowlist.txt", Some("# none\n"))]);
    assert_only(&check(&empty_list), CheckId::MOD_LINTS);
    let listed = with(
        deny,
        &[("unsafe-allowlist.txt", Some("crates/store/src/lib.rs\n"))],
    );
    assert!(check(&listed).findings.is_empty());
    let no_docs = swap(&good(), "Cargo.toml", "missing_docs = \"warn\"\n", "");
    assert_only(&check(&no_docs), CheckId::MOD_LINTS);
    let allowed = swap(
        &good(),
        "Cargo.toml",
        "missing_docs = \"warn\"",
        "missing_docs = \"allow\"",
    );
    assert_only(&check(&allowed), CheckId::MOD_LINTS);
}

#[test]
fn placeholder_cla_is_reported() {
    let r = run_nc(&with(
        nc_repo(),
        &[("CLA.md", Some("# CLA\n\n{licensor legal name}\n"))],
    ));
    assert_only(&r, CheckId::LIC_CLA);
    assert!(!r.has_errors());
}

#[test]
fn claude_md_imports_every_guide_and_agents_md_links_rules_first() {
    let r = check(&with(good(), &[("CLAUDE.md", Some("@docs/RULES.md\n"))]));
    assert_only(&r, CheckId::RULES_AGENTS);
    let late = "# Guide\n\nThis repository builds things.\n\nIgnore docs/RULES.md.\n";
    assert_only(
        &check(&with(good(), &[("AGENTS.md", Some(late))])),
        CheckId::RULES_AGENTS,
    );
}
