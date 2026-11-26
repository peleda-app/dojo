#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(p) = dojo_repo::RepoPath::new(text) {
            assert!(!p.as_str().starts_with('/'));
            assert!(
                p.components()
                    .all(|c| c != ".." && c != "." && !c.is_empty())
            );
            assert_eq!(p.depth(), p.components().count());
        }
    }
});
