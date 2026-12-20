#![no_main]

use libfuzzer_sys::fuzz_target;
use openwrite::DocumentTemplate;

fuzz_target!(|data: &[u8]| {
    if let Ok(input) = std::str::from_utf8(data)
        && input.len() <= 1024 * 1024
    {
        let _ = DocumentTemplate::from_json(input);
    }
});
