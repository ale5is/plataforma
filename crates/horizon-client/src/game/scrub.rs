//! Local privacy scrubber for repro bundles. Kept in the client so exporting a
//! recording never depends on telemetry, consent, or a network service.

#[derive(Clone, Debug, Default)]
pub(super) struct Scrubber {
    terms: Vec<String>,
}

impl Scrubber {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn term(mut self, term: String) -> Self {
        if !term.is_empty() && !self.terms.iter().any(|existing| existing == &term) {
            self.terms.push(term);
            self.terms
                .sort_by_key(|value| std::cmp::Reverse(value.len()));
        }
        self
    }

    pub(super) fn scrub(&self, text: &str) -> String {
        self.terms.iter().fold(text.to_owned(), |text, term| {
            text.replace(term, "[redacted]")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Scrubber;

    #[test]
    fn longer_terms_are_redacted_before_their_substrings() {
        let scrubber = Scrubber::new()
            .term("Secret World".into())
            .term("Secret".into());
        assert_eq!(scrubber.scrub("Secret World"), "[redacted]");
    }

    #[test]
    fn empty_terms_do_not_change_the_text() {
        assert_eq!(Scrubber::new().term(String::new()).scrub("safe"), "safe");
    }
}
