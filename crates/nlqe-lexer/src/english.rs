//! Built-in English function vocabulary.

use nlqe_core::{AggregateFn as A, CompareOp as C, Direction as D, LogicalOp as L, Relation, TextOp as T, TimeUnit as U};

use crate::{LexCategory as Cat, Lexicon, Prep, Quantifier as Q, QuestionWord as W, TemporalWord as Tw};

fn all(lx: &mut Lexicon, phrases: &[&str], cat: Cat) {
    for p in phrases {
        lx.add(p, cat);
    }
}

pub(crate) fn english() -> Lexicon {
    let mut lx = Lexicon::new();
    let cmp = |op| Cat::Comparison(Relation::Cmp(op));
    let text = |op| Cat::Comparison(Relation::Text(op));

    all(&mut lx, &["the", "a", "an"], Cat::Determiner);
    for (w, q) in [("all", Q::All), ("every", Q::Every), ("each", Q::Each), ("any", Q::Any)] {
        lx.add(w, Cat::Quantifier(q));
    }
    lx.add("what", Cat::QuestionWord(W::What));
    lx.add("which", Cat::QuestionWord(W::Which));
    lx.add("how many", Cat::QuestionWord(W::HowMany));
    lx.add("how much", Cat::QuestionWord(W::HowMuch));
    all(&mut lx, &["show", "list", "find", "give", "get", "display"], Cat::Command);

    all(&mut lx, &["greater than", "more than", "over", "above", ">"], cmp(C::Gt));
    all(&mut lx, &["at least", ">=", "greater than or equal to"], cmp(C::Gte));
    all(&mut lx, &["less than", "fewer than", "under", "below", "<"], cmp(C::Lt));
    all(&mut lx, &["at most", "<=", "less than or equal to"], cmp(C::Lte));
    all(&mut lx, &["equal to", "equals", "is", "="], cmp(C::Eq));
    all(&mut lx, &["not equal to", "!="], cmp(C::Ne));
    all(&mut lx, &["contains", "containing", "including"], text(T::Contains));
    all(&mut lx, &["starting with", "starts with"], text(T::StartsWith));
    all(&mut lx, &["ending with", "ends with"], text(T::EndsWith));

    all(&mut lx, &["and", "but"], Cat::Logical(L::And));
    lx.add("or", Cat::Logical(L::Or));
    all(&mut lx, &["not", "don't", "doesn't", "didn't", "without", "excluding"], Cat::Logical(L::Not));

    all(&mut lx, &["count", "number of"], Cat::Aggregate(A::Count));
    all(&mut lx, &["total", "sum", "sum of"], Cat::Aggregate(A::Sum));
    all(&mut lx, &["average", "avg", "mean"], Cat::Aggregate(A::Avg));
    all(&mut lx, &["minimum", "min", "smallest", "lowest"], Cat::Aggregate(A::Min));
    all(&mut lx, &["maximum", "max", "largest", "highest"], Cat::Aggregate(A::Max));
    all(&mut lx, &["top", "highest", "most", "best", "largest"], Cat::Superlative(D::Desc));
    all(&mut lx, &["bottom", "lowest", "least", "worst", "smallest"], Cat::Superlative(D::Asc));

    all(&mut lx, &["sorted by", "ordered by", "order by", "sort by"], Cat::OrderMarker);
    all(&mut lx, &["ascending", "asc"], Cat::Direction(D::Asc));
    all(&mut lx, &["descending", "desc"], Cat::Direction(D::Desc));
    all(&mut lx, &["by", "per", "for each", "grouped by"], Cat::GroupMarker);
    all(&mut lx, &["top", "first", "limit", "only"], Cat::LimitMarker);

    for (w, p) in [
        ("of", Prep::Of),
        ("in", Prep::In),
        ("with", Prep::With),
        ("from", Prep::From),
        ("for", Prep::For),
        ("on", Prep::On),
        ("at", Prep::At),
        ("between", Prep::Between),
        ("to", Prep::To),
        ("by", Prep::By),
    ] {
        lx.add(w, Cat::Preposition(p));
    }
    all(&mut lx, &["who", "that", "which", "whose", "where"], Cat::Relative);
    all(&mut lx, &["is", "are", "was", "were", "has", "have", "had", "did", "do", "does", "been"], Cat::Auxiliary);
    lx.add("'s", Cat::Possessive);

    for (w, t) in [
        ("today", Tw::Today),
        ("yesterday", Tw::Yesterday),
        ("tomorrow", Tw::Tomorrow),
        ("last", Tw::Last),
        ("next", Tw::Next),
        ("this", Tw::This),
        ("ago", Tw::Ago),
        ("since", Tw::Since),
        ("before", Tw::Before),
        ("after", Tw::After),
        ("during", Tw::During),
    ] {
        lx.add(w, Cat::Temporal(t));
    }
    for (w, u) in [("day", U::Day), ("week", U::Week), ("month", U::Month), ("quarter", U::Quarter), ("year", U::Year)] {
        lx.add(w, Cat::Temporal(Tw::Unit(u)));
        lx.add(&format!("{w}s"), Cat::Temporal(Tw::Unit(u)));
    }
    const MONTHS: [&str; 12] = [
        "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november",
        "december",
    ];
    for (i, m) in MONTHS.iter().enumerate() {
        let n = i as u8 + 1;
        lx.add(m, Cat::Temporal(Tw::MonthName(n)));
        lx.add(&m[..3], Cat::Temporal(Tw::MonthName(n)));
    }
    lx
}
