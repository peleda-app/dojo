#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = dojo_manifest::CargoManifest::parse(text);
        let _ = dojo_manifest::CargoConfig::parse(text).map(|c| c.lowers_lints());
        let _ = dojo_manifest::MiseConfig::parse(text).map(|m| m.check.map(|t| t.runs_dojo()));
        for line in text.lines().take(64) {
            let _ = dojo_manifest::MemberPattern::parse(line);
            let _ = dojo_manifest::resolve_path("crates/a", line);
        }
    }
});
