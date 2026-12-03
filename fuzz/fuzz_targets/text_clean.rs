#![no_main]
// What someone says goes through clean-up, then control-character stripping, before it is typed.
use hams_core::text::{self, Options};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &str| {
    for options in [Options { voice_commands: true, remove_fillers: true }, Options { voice_commands: false, remove_fillers: false }] {
        let typed = text::strip_controls(&text::clean(input, &options));
        assert!(!typed.chars().any(|c| c.is_control() && c != '\n'));
    }
});
