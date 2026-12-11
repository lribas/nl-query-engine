//! Phrase dictionary mapping normalized word sequences to categories.

use std::collections::BTreeMap;

use nlqe_core::DomainTerm;

use crate::LexCategory;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lexicon {
    entries: BTreeMap<Vec<String>, Vec<LexCategory>>,
    max_phrase_len: usize,
}

impl Lexicon {
    /// An empty lexicon.
    pub fn new() -> Lexicon {
        Lexicon::default()
    }

    /// The built-in English function vocabulary.
    pub fn english() -> Lexicon {
        crate::english::english()
    }

    /// Adds `cat` as a reading of `phrase` (split on whitespace, lowercased).
    pub fn add(&mut self, phrase: &str, cat: LexCategory) {
        let words: Vec<String> = phrase.split_whitespace().map(str::to_lowercase).collect();
        self.add_words(words, cat);
    }

    fn add_words(&mut self, words: Vec<String>, cat: LexCategory) {
        if words.is_empty() {
            return;
        }
        self.max_phrase_len = self.max_phrase_len.max(words.len());
        let cats = self.entries.entry(words).or_default();
        if let Err(i) = cats.binary_search(&cat) {
            cats.insert(i, cat);
        }
    }

    /// Adds every domain term as a `Term` reading of its phrase.
    pub fn add_domain_terms(&mut self, terms: &[DomainTerm]) {
        for t in terms {
            self.add_words(t.phrase.iter().map(|w| w.to_lowercase()).collect(), LexCategory::Term(t.term));
        }
    }

    /// The categories of `words` (sorted), or an empty slice.
    pub fn lookup(&self, words: &[&str]) -> &[LexCategory] {
        let key: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        self.entries.get(&key).map_or(&[], Vec::as_slice)
    }

    pub fn max_phrase_len(&self) -> usize {
        self.max_phrase_len
    }
}
