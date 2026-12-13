//! Deterministic "did you mean" suggestions.

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// Candidates within edit distance 2 of `word`, sorted by (distance, candidate).
pub fn suggest(word: &str, candidates: &[&str]) -> Vec<String> {
    let w = word.to_lowercase();
    let mut scored: Vec<(usize, String)> = candidates
        .iter()
        .map(|c| (levenshtein(&w, &c.to_lowercase()), c.to_string()))
        .filter(|(d, _)| *d <= 2)
        .collect();
    scored.sort();
    scored.dedup_by(|a, b| a.1 == b.1);
    scored.into_iter().map(|(_, c)| c).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_by_distance_then_word() {
        assert_eq!(suggest("oders", &["customer", "orders", "order", "customers"]), ["orders", "order"]);
        assert_eq!(suggest("amont", &["amount", "amount"]), ["amount"]);
        assert!(suggest("xyz", &["orders"]).is_empty());
    }
}
