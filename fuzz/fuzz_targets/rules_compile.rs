#![no_main]
// The rules file arrives from the network (signed, but the parser still sees it first).
use hams_core::rules::Rules;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &str| {
    if let Ok(rules) = Rules::parse(input) {
        let _ = rules.compile();
    }
});
