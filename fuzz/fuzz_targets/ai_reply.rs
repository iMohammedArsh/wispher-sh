#![no_main]
// The AI's answer is untrusted text: anything accepted must be safe to type.
use hams_core::llm::prompts;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, &str)| {
    let (spoken, reply) = input;
    let _ = prompts::strip_wrapping(reply);
    let _ = prompts::split_summary(reply);
    if prompts::vet_polish(spoken, reply).is_ok() {
        assert!(!reply.chars().any(|c| c.is_control() && c != '\n' && c != '\t'));
    }
});
