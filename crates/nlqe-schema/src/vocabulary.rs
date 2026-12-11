//! Vocabulary export: every name and synonym becomes a domain term.

use nlqe_core::{DomainTerm, TermRef};

use crate::model::{Collision, Entity, Field, Relationship, TermTarget};

fn phrase(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_lowercase).collect()
}

/// Assigns term refs (entities → fields → relationships → known values) and
/// returns `(targets, sorted vocabulary, collisions)`.
pub(crate) fn build(
    entities: &[Entity],
    fields: &[Field],
    relationships: &[Relationship],
) -> (Vec<TermTarget>, Vec<DomainTerm>, Vec<Collision>) {
    let mut targets = Vec::new();
    let mut vocab = Vec::new();
    let mut add = |target: TermTarget, names: Vec<&str>| {
        let term = TermRef(targets.len() as u32);
        targets.push(target);
        let mut phrases: Vec<Vec<String>> = names.into_iter().map(phrase).filter(|p| !p.is_empty()).collect();
        phrases.sort();
        phrases.dedup();
        vocab.extend(phrases.into_iter().map(|phrase| DomainTerm { phrase, term }));
    };
    for e in entities {
        let names = [e.name.as_str(), e.plural.as_str()].into_iter().chain(e.synonyms.iter().map(String::as_str));
        add(TermTarget::Entity(e.id), names.collect());
    }
    for f in fields {
        add(TermTarget::Field(f.id), std::iter::once(f.name.as_str()).chain(f.synonyms.iter().map(String::as_str)).collect());
    }
    for r in relationships {
        add(TermTarget::Relationship(r.id), std::iter::once(r.name.as_str()).chain(r.synonyms.iter().map(String::as_str)).collect());
    }
    for f in fields {
        for (index, v) in f.known_values.iter().enumerate() {
            let names = std::iter::once(v.phrase.as_str()).chain(v.synonyms.iter().map(String::as_str));
            add(TermTarget::Value { field: f.id, index }, names.collect());
        }
    }
    vocab.sort();
    let mut collisions: Vec<Collision> = Vec::new();
    for w in vocab.windows(2) {
        if w[0].phrase == w[1].phrase && w[0].term != w[1].term {
            match collisions.last_mut() {
                Some(c) if c.phrase == w[0].phrase => c.targets.push(w[1].term),
                _ => collisions.push(Collision { phrase: w[0].phrase.clone(), targets: vec![w[0].term, w[1].term] }),
            }
        }
    }
    (targets, vocab, collisions)
}
