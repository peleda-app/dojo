#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(r) = dojo_model::Registry::parse(text) {
            for e in r.iter() {
                assert!(r.get(&e.name).is_some());
            }
        }
    }
});
