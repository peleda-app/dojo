//! The dojo-repo conformance suite over real directories, symlinks included.

mod support;

#[test]
fn conformance() {
    dojo_repo::testing::repo(|fixtures| Box::new(support::build(fixtures)));
}
