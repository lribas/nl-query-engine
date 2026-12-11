# NLQE Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A compilable, unit-tested Rust workspace containing NLQE's foundational data structures and contracts (core, lexer, parser types + grammar, schema, IR, semantic contract), plus contract tests proving the models express the six reference questions.

**Architecture:** Six crates under `crates/`, acyclic: `core` ← `lexer` ← `parser`; `core` ← `schema`; `core` ← `ir`; `semantic` depends on all. Every stage returns `Outcome<T>` (value + diagnostics). IR is a tree of logical operators referring to schema objects only via opaque ids from `core`.

**Tech Stack:** Rust stable, edition 2024, Cargo workspace (resolver 3), std only.

**Spec:** `docs/superpowers/specs/2026-12-11-nlqe-foundation-design.md`

## Global Constraints

- Zero external dependencies (no `[dependencies]` outside workspace path crates; no dev-dependencies either).
- `nlqe-ir` must not depend on `nlqe-lexer`, `nlqe-parser` or `nlqe-schema`. `nlqe-lexer` must not depend on `nlqe-schema`.
- No `HashMap`/`HashSet` in any type or output that leaves a function; use `Vec`/`BTreeMap`/`BTreeSet`.
- No clock, env, or locale reads anywhere.
- All public types derive `Debug, Clone, PartialEq` (plus `Eq, PartialOrd, Ord, Hash` where no `f64` is involved).
- Diagnostic codes are tested by code, never by message text.
- Commit messages: one short line (`Add <thing>`), followed by the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass at the end of every task.

## Review Focus

1. **Non-ASCII input** (`customers in São Paulo`): spans are byte offsets on char boundaries; the rendered caret line aligns by characters. → tests in Task 1 (render) and Task 3 (tokenize).
2. **Empty / whitespace-only / `?`-only input**: `tokenize` returns an ok, empty token list without panicking. → Task 3.
3. **Impossible calendar dates** (`2026-02-30`, `2026-13-01`): error `NLQ-L003` with span, no panic; `2028-02-29` accepted. → Task 2 (`Date::new`) and Task 3.
4. **Comma-number ambiguity** (`1,000` vs `1,2` vs `10,00`): merged into one number only when every group after a comma has exactly 3 digits. → Task 3.
5. **Same phrase naming two schema objects** (entity `category` and field `product.category`; case-variant entity names `Customer`/`customer`): collision recorded and both readings reach the lattice; case-variant names are a duplicate error. → Task 7 and Task 4.

---

### Task 1: Workspace + `nlqe-core` diagnostics

**Files:**
- Create: `Cargo.toml` (workspace: `members = ["crates/*"]`, `resolver = "3"`, `[workspace.package] edition = "2024"`, `[workspace.lints.clippy] all = "warn"`; every crate's `Cargo.toml` has `[lints] workspace = true`)
- Create: `crates/nlqe-core/Cargo.toml`, `crates/nlqe-core/src/lib.rs`
- Create: `crates/nlqe-core/src/span.rs`, `crates/nlqe-core/src/ids.rs`, `crates/nlqe-core/src/diagnostic.rs`, `crates/nlqe-core/src/outcome.rs`
- Tests: inline `#[cfg(test)]` modules in each file

**Interfaces:**
- Produces:
  - `Span { pub start: usize, pub end: usize }`; `Span::new(start, end) -> Span` (asserts `start <= end`); `Span::to(self, other: Span) -> Span` (covering span).
  - `EntityId(pub u32)`, `FieldId(pub u32)`, `RelationshipId(pub u32)`, `TermRef(pub u32)`.
  - `Severity { Error, Warning, Note }`; `Stage { Lexer, Parser, Semantic, Schema, Ir, Planner, Executor }`.
  - `DiagnosticCode` — single enum, variants listed below; `fn as_str(&self) -> &'static str`; `fn stage(&self) -> Stage`.
  - `Alternative { pub description: String, pub span: Option<Span> }`.
  - `Diagnostic { code, severity, stage, message, span: Option<Span>, labels: Vec<(Span, String)>, notes: Vec<String>, suggestions: Vec<String>, alternatives: Vec<Alternative> }` with `Diagnostic::error(code, msg)`, `::warning(..)`, `::note(..)` (stage taken from `code.stage()`), builder methods `with_span`, `with_label`, `with_note`, `with_suggestion`, `with_alternative`, and `is_ambiguity(&self) -> bool`, `render(&self, source: &str) -> String`, `impl Display` (= header line only).
  - `Outcome<T> { pub value: Option<T>, pub diagnostics: Vec<Diagnostic> }` with `ok(T)`, `ok_with(T, Vec<Diagnostic>)`, `fail(Vec<Diagnostic>)` (asserts at least one `Error`), `has_errors()`, `map(f)`, `into_result(self) -> Result<(T, Vec<Diagnostic>), Vec<Diagnostic>>`.

`DiagnosticCode` variants and strings (later tasks use exactly these):

| Variant | String | Stage |
|---|---|---|
| `UnterminatedQuote` | `NLQ-L001` | Lexer |
| `InvalidNumber` | `NLQ-L002` | Lexer |
| `InvalidDate` | `NLQ-L003` | Lexer |
| `UnexpectedCharacter` | `NLQ-L004` | Lexer |
| `UndefinedNonTerminal` | `NLQ-P001` | Parser |
| `UnreachableNonTerminal` | `NLQ-P002` | Parser |
| `NonProductiveNonTerminal` | `NLQ-P003` | Parser |
| `EmptySchema` | `NLQ-S001` | Schema |
| `DuplicateEntityName` | `NLQ-S002` | Schema |
| `DuplicateFieldName` | `NLQ-S003` | Schema |
| `MissingIdentity` | `NLQ-S004` | Schema |
| `IncompatibleRelationshipTypes` | `NLQ-S005` | Schema |
| `DuplicateRelationshipName` | `NLQ-S006` | Schema |
| `UnknownReference` | `NLQ-S007` | Schema |
| `UnknownColumn` | `NLQ-I001` | Ir |
| `UnboundBinding` | `NLQ-I002` | Ir |
| `DuplicateColumn` | `NLQ-I003` | Ir |
| `ZeroLimit` | `NLQ-I004` | Ir |
| `EmptyConnective` | `NLQ-I005` | Ir |
| `DuplicateBinding` | `NLQ-I006` | Ir |
| `MissingAggregateArgument` | `NLQ-I007` | Ir |
| `Unsupported` | `NLQ-M001` | Semantic |

- [ ] **Step 1: Write failing tests** in `diagnostic.rs` and `outcome.rs`:

```rust
#[test]
fn render_underlines_span_by_chars() {
    let src = "customers in São Paulo \"x";
    let start = src.find('"').unwrap();
    let d = Diagnostic::error(DiagnosticCode::UnterminatedQuote, "unterminated quoted string")
        .with_span(Span::new(start, src.len()))
        .with_note("close the string with \"")
        .with_suggestion("add a closing quote");
    let expected = format!(
        "error[NLQ-L001]: unterminated quoted string\n  | {src}\n  | {}^^\n  = note: close the string with \"\n  = help: add a closing quote\n",
        " ".repeat(23)); // 23 chars precede the quote; "ã" is 2 bytes but 1 column
    assert_eq!(d.render(src), expected);
}

#[test]
fn alternatives_make_ambiguity() {
    let d = Diagnostic::error(DiagnosticCode::Unsupported, "x")
        .with_alternative(Alternative { description: "a".into(), span: None });
    assert!(d.is_ambiguity());
    assert_eq!(d.stage, Stage::Semantic);
    assert_eq!(DiagnosticCode::ZeroLimit.as_str(), "NLQ-I004");
}

#[test] #[should_panic] fn fail_requires_error() { Outcome::<()>::fail(vec![Diagnostic::warning(DiagnosticCode::Unsupported, "w")]); }

#[test]
fn ok_with_keeps_warnings() {
    let o = Outcome::ok_with(1, vec![Diagnostic::warning(DiagnosticCode::Unsupported, "w")]);
    assert!(!o.has_errors());
    assert_eq!(o.map(|v| v + 1).value, Some(2));
}
```

Render format: line 1 `{severity}[{code}]: {message}` (severity lowercase); if span: `  | {line containing span.start}` then `  | {N spaces}{M carets}` where N = chars from line start to `span.start`, M = max(1, chars in span clipped to that line); then each note `  = note: …`, each suggestion `  = help: …`, each alternative `  - {description}`. Every line ends with `\n`.

- [ ] **Step 2: Run** `cargo test -p nlqe-core` — expect compile failure (types missing).
- [ ] **Step 3: Implement** the types and functions listed under Interfaces.
- [ ] **Step 4: Run** `cargo test -p nlqe-core && cargo clippy --workspace --all-targets -- -D warnings` — expect PASS.
- [ ] **Step 5: Commit** `git add -A && git commit -m "Add workspace and nlqe-core diagnostics"` (+ trailer).

---

### Task 2: `nlqe-core` shared vocabulary and calendar types

**Files:**
- Create: `crates/nlqe-core/src/vocab.rs`, `crates/nlqe-core/src/time.rs`; Modify: `crates/nlqe-core/src/lib.rs` (re-export)

**Interfaces:**
- Produces:
  - `CompareOp { Eq, Ne, Gt, Gte, Lt, Lte }`; `TextOp { Contains, StartsWith, EndsWith }`; `Relation { Cmp(CompareOp), Text(TextOp) }`.
  - `LogicalOp { And, Or, Not }`; `AggregateFn { Count, Sum, Avg, Min, Max }`; `Direction { Asc, Desc }`; `TimeUnit { Day, Week, Month, Quarter, Year }`.
  - `DomainTerm { pub phrase: Vec<String>, pub term: TermRef }` (phrase = normalized lowercase words).
  - `Date` (private fields `year: i32, month: u8, day: u8`): `Date::new(y, m, d) -> Option<Date>`, `Date::parse_iso(&str) -> Option<Date>` (exactly `YYYY-MM-DD`), `year()/month()/day()`, `days_since_epoch(&self) -> i64` (1970-01-01 = 0), `Date::from_days_since_epoch(i64) -> Date`, `Display` = `YYYY-MM-DD`.
  - `DateTime { unix_seconds: i64 }` (UTC instant): `from_unix_seconds(i64)`, `unix_seconds()`, `DateTime::start_of_day(date: Date, utc_offset_minutes: i32) -> DateTime` (local midnight → UTC), `date_utc(&self) -> Date`, `Display` = `YYYY-MM-DDTHH:MM:SSZ`.

Date conversions use Howard Hinnant's `days_from_civil` / `civil_from_days` algorithms (proleptic Gregorian).

- [ ] **Step 1: Write failing tests** in `time.rs`:

```rust
#[test] fn rejects_impossible_dates() {
    assert!(Date::new(2026, 2, 30).is_none());
    assert!(Date::new(2026, 13, 1).is_none());
    assert!(Date::new(2100, 2, 29).is_none());
    assert!(Date::new(2028, 2, 29).is_some());
    assert!(Date::new(2000, 2, 29).is_some());
}
#[test] fn epoch_round_trip() {
    let d = Date::new(2026, 12, 11).unwrap();
    assert_eq!(Date::new(1970, 1, 1).unwrap().days_since_epoch(), 0);
    assert_eq!(d.days_since_epoch(), 20_798);
    assert_eq!(Date::from_days_since_epoch(20_798), d);
    assert_eq!(Date::from_days_since_epoch(-1), Date::new(1969, 12, 31).unwrap());
}
#[test] fn parse_and_display() {
    assert_eq!(Date::parse_iso("2026-01-31").unwrap().to_string(), "2026-01-31");
    assert!(Date::parse_iso("2026-1-31").is_none());
    assert!(Date::parse_iso("2026-02-30").is_none());
}
#[test] fn local_midnight_to_utc() {
    let d = Date::new(2026, 12, 11).unwrap();
    // Lisbon winter = UTC+0; São Paulo = UTC-3
    assert_eq!(DateTime::start_of_day(d, 0).to_string(), "2026-12-11T00:00:00Z");
    assert_eq!(DateTime::start_of_day(d, -180).to_string(), "2026-12-11T03:00:00Z");
}
```

- [ ] **Step 2: Run** `cargo test -p nlqe-core` — expect compile failure.
- [ ] **Step 3: Implement** the types above.
- [ ] **Step 4: Run** `cargo test -p nlqe-core` + clippy — expect PASS.
- [ ] **Step 5: Commit** `"Add shared vocabulary and date types"`.

---

### Task 3: `nlqe-lexer` tokenizer

**Files:**
- Create: `crates/nlqe-lexer/Cargo.toml` (dep: `nlqe-core`), `src/lib.rs`, `src/token.rs`, `src/tokenize.rs`

**Interfaces:**
- Consumes: `Span`, `Diagnostic`, `DiagnosticCode::{UnterminatedQuote, InvalidNumber, InvalidDate, UnexpectedCharacter}`, `Outcome`, `Date::parse_iso`.
- Produces:
  - `TokenKind { Word, Number, Quoted, Date, Symbol, Punct }`
  - `Token { pub kind: TokenKind, pub text: String, pub norm: String, pub span: Span }`
  - `pub fn tokenize(input: &str) -> Outcome<Vec<Token>>` — always returns `Some(tokens)`; errors are reported alongside (error recovery: skip the bad char / close the quote at end of input) so later stages can still be inspected. Note this means `value` may be `Some` with errors present; document it on the function.

Rules (exact):
- Whitespace separates tokens and is never a token.
- **Word**: starts with an alphabetic char; continues with alphanumerics, `-` or `'` when followed by an alphabetic char. A trailing `'s` (or `’s`) is split off as its own Word with norm `'s`. `norm` = `text.to_lowercase()`.
- **Number**: ASCII digits; `,` followed by exactly 3 digits (and then not a 4th digit) continues the number; one `.` followed by a digit starts the fraction. `norm` removes commas (`1,000.50` → `1000.50`). Otherwise `,` is Punct.
- **Date**: `\d{4}-\d{2}-\d{2}` not followed by a digit; `norm` = same text. If `Date::parse_iso` fails → `NLQ-L003` with the token span; token still emitted as `Date`.
- **Quoted**: `"…"`; `text` includes quotes, `norm` = inner text verbatim (case kept), span covers quotes. No closing quote → `NLQ-L001`, token runs to end of input.
- **Symbol**: longest of `>=`, `<=`, `!=`, `>`, `<`, `=`; `norm` = text.
- **Punct**: `,` `(` `)` `;` `:`.
- `?`, `.`, `!` are dropped when only whitespace follows them; elsewhere they (and any other char) raise `NLQ-L004` with the char's span and are skipped.

- [ ] **Step 1: Write failing tests** in `tokenize.rs` (helper `norms(&str) -> Vec<String>` and `kinds`):

```rust
#[test] fn basic_sentence() {
    assert_eq!(norms("Show ALL customers in Lisbon?"), ["show", "all", "customers", "in", "lisbon"]);
}
#[test] fn spans_on_non_ascii() {
    let src = "customers in São Paulo";
    let toks = tokenize(src).value.unwrap();
    assert_eq!(&src[toks[2].span.start..toks[2].span.end], "São");
    assert_eq!(&src[toks[3].span.start..toks[3].span.end], "Paulo");
}
#[test] fn empty_inputs() {
    for s in ["", "   ", "?"] { let o = tokenize(s); assert!(o.diagnostics.is_empty()); assert!(o.value.unwrap().is_empty()); }
}
#[test] fn numbers_and_commas() {
    assert_eq!(norms("1,000.50"), ["1000.50"]);
    assert_eq!(norms("1,2"), ["1", ",", "2"]);
    assert_eq!(norms("10,00"), ["10", ",", "00"]);
    assert_eq!(norms("1,0000"), ["1", ",", "0000"]);
}
#[test] fn dates() {
    assert_eq!(kinds("2026-01-31"), [TokenKind::Date]);
    let o = tokenize("since 2026-02-30");
    assert_eq!(o.diagnostics[0].code, DiagnosticCode::InvalidDate);
    assert_eq!(o.diagnostics[0].span, Some(Span::new(6, 16)));
}
#[test] fn quoted_keeps_case_and_unterminated_errors() {
    let toks = tokenize("named \"Ana Lima\"").value.unwrap();
    assert_eq!((toks[1].kind, toks[1].norm.as_str()), (TokenKind::Quoted, "Ana Lima"));
    assert_eq!(tokenize("named \"Ana").diagnostics[0].code, DiagnosticCode::UnterminatedQuote);
}
#[test] fn symbols_possessive_and_contractions() {
    assert_eq!(norms("amount >= 100"), ["amount", ">=", "100"]);
    assert_eq!(norms("customer's city"), ["customer", "'s", "city"]);
    assert_eq!(norms("don't e-mail"), ["don't", "e-mail"]);
}
#[test] fn unexpected_char_reported_and_skipped() {
    let o = tokenize("price @ 5");
    assert_eq!(o.diagnostics[0].code, DiagnosticCode::UnexpectedCharacter);
    assert_eq!(norms_of(&o.value.unwrap()), ["price", "5"]);
}
```

- [ ] **Step 2: Run** `cargo test -p nlqe-lexer` — expect compile failure.
- [ ] **Step 3: Implement** `tokenize` as a single forward scan over `char_indices()`.
- [ ] **Step 4: Run** `cargo test -p nlqe-lexer` + clippy — expect PASS.
- [ ] **Step 5: Commit** `"Add tokenizer"`.

---

### Task 4: `nlqe-lexer` categories, lexicon and lattice

**Files:**
- Create: `crates/nlqe-lexer/src/category.rs`, `src/lexicon.rs`, `src/english.rs`, `src/lattice.rs`

**Interfaces:**
- Consumes: `Token`, `TokenKind`, core vocab enums, `TermRef`, `DomainTerm`, `TimeUnit`.
- Produces:
  - `LexCategory` (derives `Ord`): `Determiner, Quantifier(Quantifier), QuestionWord(QuestionWord), Command, Comparison(Relation), Logical(LogicalOp), Aggregate(AggregateFn), Superlative(Direction), OrderMarker, Direction(Direction), GroupMarker, LimitMarker, Preposition(Prep), Relative, Auxiliary, Possessive, Temporal(TemporalWord), Number, Literal, Date, Symbol, Punctuation, Term(TermRef), Content`.
  - `Quantifier { All, Every, Each, Any }`; `QuestionWord { What, Which, HowMany, HowMuch }`; `Prep { Of, In, With, From, For, On, At, Between, To, By }`; `TemporalWord { Today, Yesterday, Tomorrow, Last, Next, This, Ago, Since, Before, After, During, Unit(TimeUnit), MonthName(u8) }`.
  - `CategoryKind` — payload-free mirror of `LexCategory`; `LexCategory::kind(&self) -> CategoryKind`.
  - `Lexicon`: `new() -> Lexicon` (empty), `english() -> Lexicon`, `add(&mut self, phrase: &str, cat: LexCategory)` (splits on whitespace, lowercases, ignores exact duplicates), `add_domain_terms(&mut self, terms: &[DomainTerm])` (adds `Term(term)`), `lookup(&self, words: &[&str]) -> &[LexCategory]` (sorted), `max_phrase_len(&self) -> usize`. Storage: `BTreeMap<Vec<String>, Vec<LexCategory>>`.
  - `Reading { pub category: LexCategory, pub start: usize, pub len: usize, pub span: Span }` (start/len in tokens).
  - `LexLattice { pub tokens: Vec<Token>, pub readings: Vec<Vec<Reading>> }` — `readings[i]` = readings starting at token `i`, ordered by `len` descending then `category` ascending.
  - `pub fn classify(tokens: Vec<Token>, lexicon: &Lexicon) -> LexLattice`.

Classification rules: `Number`→`Number`, `Quoted`→`Literal`, `Date`→`Date` (single reading each, never part of a phrase). `Symbol` tokens: lexicon lookup, else `Symbol`. `Punct`: lexicon lookup, else `Punctuation`. Words: every lexicon phrase of length 1..=max that matches the following Word/Symbol tokens' `norm`s adds a reading per category. A Word position with no reading at all gets `Content` (len 1).

`english()` must contain at least (each line: phrases → category):
- `the a an` → Determiner; `all every each any` → Quantifier
- `what which` → QuestionWord; `how many` → HowMany; `how much` → HowMuch
- `show list find give get display` → Command
- `greater than, more than, over, above, >` → Cmp(Gt); `at least, >=` → Cmp(Gte); `less than, fewer than, under, below, <` → Cmp(Lt); `at most, <=` → Cmp(Lte); `equal to, equals, is, =` → Cmp(Eq); `not equal to, !=` → Cmp(Ne); `greater than or equal to` → Cmp(Gte); `less than or equal to` → Cmp(Lte); `contains, containing, including` → Text(Contains); `starting with, starts with` → Text(StartsWith); `ending with, ends with` → Text(EndsWith)
- `and but` → And; `or` → Or; `not, don't, doesn't, didn't, without, excluding` → Not
- `count, number of` → Count; `total, sum, sum of` → Sum; `average, avg, mean` → Avg; `minimum, min, smallest, lowest` → Min; `maximum, max, largest, highest` → Max
- `top, highest, most, best, largest` → Superlative(Desc); `bottom, lowest, least, worst, smallest` → Superlative(Asc)
- `sorted by, ordered by, order by, sort by` → OrderMarker; `ascending, asc` → Direction(Asc); `descending, desc` → Direction(Desc)
- `by, per, for each, grouped by` → GroupMarker; `top, first, limit, only` → LimitMarker
- `of in with from for on at between to by` → Preposition(..)
- `who that which whose where` → Relative; `is are was were has have had did do does been` → Auxiliary; `'s` → Possessive
- `today yesterday tomorrow last next this ago since before after during` → Temporal(..); `day(s) week(s) month(s) quarter(s) year(s)` → Unit(..); `january … december` (+ `jan … dec`) → MonthName(1..=12)

(Words deliberately listed in several groups — `top`, `by`, `which`, `is`, `highest`, `lowest`, `largest`, `smallest` — keep every reading.)

- [ ] **Step 1: Write failing tests** in `lattice.rs`:

```rust
fn lat(src: &str) -> LexLattice { classify(tokenize(src).value.unwrap(), &Lexicon::english()) }
fn cats(l: &LexLattice, i: usize) -> Vec<(LexCategory, usize)> { l.readings[i].iter().map(|r| (r.category, r.len)).collect() }

#[test] fn top_has_two_readings() {
    let l = lat("top 5 products");
    assert!(cats(&l, 0).contains(&(LexCategory::Superlative(Direction::Desc), 1)));
    assert!(cats(&l, 0).contains(&(LexCategory::LimitMarker, 1)));
}
#[test] fn longest_first_but_all_kept() {
    let l = lat("amount greater than or equal to 100");
    assert_eq!(l.readings[1][0], Reading { category: LexCategory::Comparison(Relation::Cmp(CompareOp::Gte)), start: 1, len: 5, span: Span::new(7, 31) });
    assert!(cats(&l, 1).contains(&(LexCategory::Comparison(Relation::Cmp(CompareOp::Gt)), 2)));
}
#[test] fn unknown_word_is_content_and_literals_classified() {
    let l = lat("customers named \"Ana\" since 2026-01-31");
    assert_eq!(cats(&l, 0), [(LexCategory::Content, 1)]);
    assert_eq!(cats(&l, 2), [(LexCategory::Literal, 1)]);
    assert_eq!(cats(&l, 4), [(LexCategory::Date, 1)]);
}
#[test] fn domain_terms_join_builtin_readings() {
    let mut lx = Lexicon::english();
    lx.add_domain_terms(&[DomainTerm { phrase: vec!["order".into()], term: TermRef(0) },
                          DomainTerm { phrase: vec!["order".into(), "date".into()], term: TermRef(1) }]);
    let l = classify(tokenize("order by order date").value.unwrap(), &lx);
    assert!(cats(&l, 0).contains(&(LexCategory::OrderMarker, 2)));
    assert!(cats(&l, 0).contains(&(LexCategory::Term(TermRef(0)), 1)));
    assert_eq!(l.readings[2][0].category, LexCategory::Term(TermRef(1)));
}
#[test] fn classification_is_deterministic() { assert_eq!(lat("top 5 products by total sales"), lat("top 5 products by total sales")); }
```

- [ ] **Step 2: Run** `cargo test -p nlqe-lexer` — expect compile failure.
- [ ] **Step 3: Implement** categories, `Lexicon`, `english()`, `classify`.
- [ ] **Step 4: Run** `cargo test -p nlqe-lexer` + clippy — expect PASS.
- [ ] **Step 5: Commit** `"Add lexicon and lexical lattice"`.

---

### Task 5: `nlqe-parser` grammar representation

**Files:**
- Create: `crates/nlqe-parser/Cargo.toml` (deps: `nlqe-core`, `nlqe-lexer`), `src/lib.rs`, `src/grammar.rs`

**Interfaces:**
- Consumes: `LexCategory`, `CategoryKind`, diagnostics codes `NLQ-P001..P003`.
- Produces:
  - `NonTerminalId(pub u32)`, `ProductionId(pub u32)`.
  - `CategoryPattern { Exact(LexCategory), Kind(CategoryKind) }` with `matches(&self, &LexCategory) -> bool`.
  - `Symbol { Terminal(CategoryPattern), NonTerminal(NonTerminalId) }`.
  - `AstAction` (closed enum): `PassThrough, Query, ListRequest, CountRequest, MeasureRequest, NounPhrase, TermPhrase, AttributePhrase, MeasurePhrase, Prepositional, Adjective, ConditionModifier, Compare, TemporalCondition, And, Or, Not, Grouping, Ordering, Limit, ValueLiteral, Temporal`.
  - `Production { pub id: ProductionId, pub lhs: NonTerminalId, pub rhs: Vec<Symbol>, pub action: AstAction }`.
  - `Grammar { pub start: NonTerminalId, pub nonterminals: Vec<String>, pub productions: Vec<Production> }` with `validate(&self) -> Vec<Diagnostic>`, `productions_for(&self, NonTerminalId) -> impl Iterator<Item=&Production>`, `impl Display`.
  - `GrammarBuilder`: `new()`, `nonterminal(&mut self, name: &str) -> NonTerminalId` (idempotent by name), `production(&mut self, lhs, rhs: Vec<Symbol>, action) -> ProductionId`, `build(self, start: NonTerminalId) -> Outcome<Grammar>` (value present only if `validate` yields no errors).

Validation: **undefined** = nonterminal with no production (P001); **unreachable** = not reachable from start (P002); **non-productive** = cannot derive an all-terminal string, computed by fixpoint (P003). Each diagnostic is an `Error` naming the nonterminal; one per offending nonterminal, in id order, codes in order P001, P002, P003. An undefined nonterminal is not also reported as non-productive.

Display format: one line per production, `{lhs} -> {symbols space-separated} [{action:?}]`; nonterminal by name, terminal as `<{Debug of pattern payload}>` (`<Comparison>` for `Kind`, `<Comparison(Cmp(Gt))>` for `Exact`); empty rhs as `ε`.

- [ ] **Step 1: Write failing tests** in `grammar.rs`:

```rust
#[test] fn sample_grammar_validates_and_prints() {
    let mut g = GrammarBuilder::new();
    let q = g.nonterminal("Query"); let np = g.nonterminal("NounPhrase");
    g.production(q, vec![Symbol::Terminal(CategoryPattern::Kind(CategoryKind::Command)), Symbol::NonTerminal(np)], AstAction::ListRequest);
    g.production(np, vec![Symbol::Terminal(CategoryPattern::Kind(CategoryKind::Term))], AstAction::NounPhrase);
    g.production(np, vec![], AstAction::PassThrough);
    let out = g.build(q);
    assert!(out.diagnostics.is_empty());
    assert_eq!(out.value.unwrap().to_string(),
"Query -> <Command> NounPhrase [ListRequest]
NounPhrase -> <Term> [NounPhrase]
NounPhrase -> ε [PassThrough]
");
}
#[test] fn reports_undefined_unreachable_nonproductive() {
    let mut g = GrammarBuilder::new();
    let q = g.nonterminal("Query"); let a = g.nonterminal("Undefined");
    let b = g.nonterminal("Orphan"); let c = g.nonterminal("Loop");
    g.production(q, vec![Symbol::NonTerminal(a)], AstAction::Query);
    g.production(q, vec![Symbol::NonTerminal(c)], AstAction::Query);
    g.production(b, vec![Symbol::Terminal(CategoryPattern::Kind(CategoryKind::Content))], AstAction::PassThrough);
    g.production(c, vec![Symbol::NonTerminal(c)], AstAction::PassThrough);
    let out = g.build(q);
    assert!(out.value.is_none());
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, [DiagnosticCode::UndefinedNonTerminal, DiagnosticCode::UnreachableNonTerminal, DiagnosticCode::NonProductiveNonTerminal]);
}
#[test] fn pattern_matching() {
    let gt = LexCategory::Comparison(Relation::Cmp(CompareOp::Gt));
    assert!(CategoryPattern::Kind(CategoryKind::Comparison).matches(&gt));
    assert!(!CategoryPattern::Exact(LexCategory::Comparison(Relation::Cmp(CompareOp::Lt))).matches(&gt));
}
```

- [ ] **Step 2: Run** `cargo test -p nlqe-parser` — expect compile failure.
- [ ] **Step 3: Implement** the grammar module.
- [ ] **Step 4: Run** `cargo test -p nlqe-parser` + clippy — expect PASS.
- [ ] **Step 5: Commit** `"Add grammar representation"`.

---

### Task 6: `nlqe-parser` AST types and printer

**Files:**
- Create: `crates/nlqe-parser/src/ast.rs`, `src/ast_print.rs`

**Interfaces:**
- Consumes: `Span`, `TermRef`, `Relation`, `AggregateFn`, `Direction`, `TimeUnit`, `Date`, `Quantifier`, `Prep` (from lexer).
- Produces (all derive `Debug, Clone, PartialEq, Eq`, every node has `span: Span` except plain enums): the types of spec §6.4, with these refinements:
  - `Form { Command, Question }`; `QueryAst { form, request: Request, span }`.
  - `Request { List { target: NounPhrase }, Count { target: NounPhrase }, Measure { measures: Vec<MeasurePhrase>, target: Option<NounPhrase> } }`.
  - `NounPhrase { quantifier: Option<Quantifier>, head: TermPhrase, modifiers: Vec<Modifier>, grouping: Vec<AttributePhrase>, ordering: Vec<OrderPhrase>, limit: Option<LimitPhrase>, span }`.
  - `Modifier { Prepositional { prep: Prep, object: NounPhrase, span }, Condition(Condition), Adjective { word: TermPhrase, span } }`.
  - `Condition { And(Vec<Condition>), Or(Vec<Condition>), Not(Box<Condition>), Compare { subject: Operand, relation: Relation, object: Operand, span }, Temporal { subject: Option<AttributePhrase>, expr: TemporalExpr, span } }`.
  - `Operand { Attribute(AttributePhrase), Measure(MeasurePhrase), Value(ValueLit) }`.
  - `ValueLit { Number { text: String, span }, Text { text: String, span }, Date { date: Date, span }, Term(TermPhrase) }` — numbers kept as canonical text so the AST stays `Eq`.
  - `AttributePhrase { path: Vec<TermPhrase>, span }`; `MeasurePhrase { func: AggregateFn, of: Option<AttributePhrase>, span }`; `OrderPhrase { key: Operand, direction: Option<Direction>, span }`; `LimitPhrase { count: u64, span }`; `TermPhrase { words: Vec<String>, term: Option<TermRef>, span }`.
  - `TemporalExpr { Absolute(Date), Month { year: i32, month: u8 }, Year(i32), Named(NamedPeriod), Relative { amount: u32, unit: TimeUnit, dir: RelDir }, Range { from: Box<TemporalExpr>, to: Box<TemporalExpr> }, Before(Box<TemporalExpr>), After(Box<TemporalExpr>) }`; `NamedPeriod { Today, Yesterday, Tomorrow, ThisWeek, ThisMonth, ThisQuarter, ThisYear }`; `RelDir { Last, Next, Ago }`.
  - `pub fn print_ast(ast: &QueryAst) -> String`.

Printer rules: one node per line, children indented two spaces more than parent, spans never printed, `TermPhrase` printed as its words joined by space in double quotes, enum payloads via `Debug`, empty collections omitted, trailing `\n`. Node labels: `Query <Form>`, `List`/`Count`/`Measure`, `NounPhrase "<head>"` (+ ` quantifier=<Q>` if any), `Prepositional <Prep>`, `Adjective "<word>"`, `And`/`Or`/`Not`, `Compare <Relation>`, `Attribute "<a>" . "<b>"`, `Measure <Fn>`, `Value <number|"text"|date|term>`, `Temporal`, `GroupBy`, `OrderBy <Direction|default>`, `Limit <n>`, temporal exprs by `Debug`.

- [ ] **Step 1: Write the failing test** (`ast_print.rs`) for reference question 1, `show all customers in Lisbon`:

```rust
#[test] fn prints_list_with_prepositional_modifier() {
    let s = Span::new(0, 0);
    let tp = |w: &str| TermPhrase { words: vec![w.into()], term: None, span: s };
    let np = |head: &str| NounPhrase { quantifier: None, head: tp(head), modifiers: vec![], grouping: vec![], ordering: vec![], limit: None, span: s };
    let mut customers = np("customers");
    customers.quantifier = Some(Quantifier::All);
    customers.modifiers.push(Modifier::Prepositional { prep: Prep::In, object: np("lisbon"), span: s });
    let ast = QueryAst { form: Form::Command, request: Request::List { target: customers }, span: s };
    assert_eq!(print_ast(&ast),
"Query Command
  List
    NounPhrase \"customers\" quantifier=All
      Prepositional In
        NounPhrase \"lisbon\"
");
}
```

- [ ] **Step 2: Run** `cargo test -p nlqe-parser` — expect compile failure.
- [ ] **Step 3: Implement** AST types and `print_ast`.
- [ ] **Step 4: Run** `cargo test -p nlqe-parser` + clippy — expect PASS.
- [ ] **Step 5: Commit** `"Add AST model and printer"`.

---

### Task 7: `nlqe-schema` model, builder, validation, vocabulary

**Files:**
- Create: `crates/nlqe-schema/Cargo.toml` (dep: `nlqe-core`), `src/lib.rs`, `src/model.rs`, `src/builder.rs`, `src/vocabulary.rs`

**Interfaces:**
- Consumes: ids, `TermRef`, `DomainTerm`, `Outcome`, schema diagnostic codes.
- Produces:
  - `DataType { String, Integer, Float, Decimal, Boolean, Date, DateTime, Identifier, Array(Box<DataType>) }`; `Cardinality { OneToOne, ManyToOne, OneToMany }`.
  - `KnownValue { pub phrase: String, pub synonyms: Vec<String>, pub stored: String }`.
  - `Field { id: FieldId, entity: EntityId, name, synonyms, path: Vec<String>, data_type, known_values: Vec<KnownValue> }`.
  - `Entity { id, name, plural, synonyms, storage_name, fields: Vec<FieldId>, identity: FieldId, default_display: Vec<FieldId>, default_date: Option<FieldId> }` (refinement of spec's `temporal_role`: one default date field per entity).
  - `Relationship { id, name, synonyms, from: (EntityId, FieldId), to: (EntityId, FieldId), cardinality }`.
  - `TermTarget { Entity(EntityId), Field(FieldId), Relationship(RelationshipId), Value { field: FieldId, index: usize } }`.
  - `Collision { pub phrase: Vec<String>, pub targets: Vec<TermRef> }`.
  - `Schema` accessors: `entities()`, `entity(EntityId)`, `entity_by_name(&str)` (matches name or plural, case-insensitive), `field(FieldId)`, `relationships()`, `relationship(RelationshipId)`, `vocabulary() -> &[DomainTerm]`, `term(TermRef) -> Option<&TermTarget>`, `collisions() -> &[Collision]`.
  - `SchemaBuilder`: `new()`; `entity(&mut self, name, plural, storage_name) -> EntityId`; `entity_synonym(EntityId, &str)`; `field(&mut self, EntityId, name: &str, path: &[&str], DataType) -> FieldId`; `field_synonym(FieldId, &str)`; `known_value(FieldId, phrase: &str, stored: &str, synonyms: &[&str])`; `identity(EntityId, FieldId)`; `default_display(EntityId, &[FieldId])`; `default_date(EntityId, FieldId)`; `relationship(&mut self, name: &str, from: FieldId, to: FieldId, Cardinality) -> RelationshipId`; `relationship_synonym(RelationshipId, &str)`; `build(self) -> Outcome<Schema>`.

Ids: dense, declaration order; `FieldId` is global across the schema. Validation (all errors): S001 no entities; S002 two entities share a name/plural case-insensitively; S003 two fields of one entity share a name case-insensitively; S004 identity unset; S005 relationship ends' types differ (`Array(T)` vs `T` compatible); S006 duplicate relationship name; S007 any id not created by this builder.

Vocabulary: TermRefs assigned in order entities → fields → relationships → known values (in declaration order). Phrases: entity name, plural, synonyms; field name + synonyms; relationship name + synonyms; known-value phrase + synonyms; each lowercased and split on whitespace, deduplicated per target. `vocabulary()` sorted by `(phrase, term)`. A collision = a phrase with ≥2 distinct TermRefs; `collisions()` sorted by phrase.

- [ ] **Step 1: Write failing tests** in `builder.rs`:

```rust
fn mini() -> SchemaBuilder {
    let mut b = SchemaBuilder::new();
    let p = b.entity("product", "products", "products");
    let id = b.field(p, "id", &["_id"], DataType::Identifier); b.identity(p, id);
    b.field(p, "category", &["category"], DataType::String);
    let c = b.entity("category", "categories", "categories");
    let cid = b.field(c, "id", &["_id"], DataType::Identifier); b.identity(c, cid);
    b
}
#[test] fn builds_and_records_collision() {
    let s = mini().build().value.unwrap();
    let col = s.collisions().iter().find(|c| c.phrase == ["category"]).unwrap();
    assert_eq!(col.targets.len(), 2);
    assert!(s.vocabulary().windows(2).all(|w| (&w[0].phrase, w[0].term) <= (&w[1].phrase, w[1].term)));
}
#[test] fn case_variant_entities_are_duplicates() {
    let mut b = mini(); let e = b.entity("Product", "Products", "x");
    let f = b.field(e, "id", &["_id"], DataType::Identifier); b.identity(e, f);
    assert_eq!(b.build().diagnostics[0].code, DiagnosticCode::DuplicateEntityName);
}
#[test] fn missing_identity_and_empty() {
    assert_eq!(SchemaBuilder::new().build().diagnostics[0].code, DiagnosticCode::EmptySchema);
    let mut b = SchemaBuilder::new(); b.entity("x", "xs", "xs");
    assert_eq!(b.build().diagnostics[0].code, DiagnosticCode::MissingIdentity);
}
#[test] fn relationship_types_must_match() {
    let mut b = mini();
    // product.category is FieldId(1) (String), category.id is FieldId(2) (Identifier)
    b.relationship("in", FieldId(1), FieldId(2), Cardinality::ManyToOne);
    assert_eq!(b.build().diagnostics[0].code, DiagnosticCode::IncompatibleRelationshipTypes);
    let mut b = mini();
    let p = EntityId(0);
    let tags = b.field(p, "category_ids", &["category_ids"], DataType::Array(Box::new(DataType::Identifier)));
    b.relationship("tagged", tags, FieldId(2), Cardinality::OneToMany);
    assert!(b.build().diagnostics.is_empty());
}
#[test] fn nested_path_kept() {
    let mut b = mini();
    let city = b.field(EntityId(0), "city", &["address", "city"], DataType::String);
    assert_eq!(b.build().value.unwrap().field(city).path, ["address", "city"]);
}
```

- [ ] **Step 2: Run** `cargo test -p nlqe-schema` — expect compile failure.
- [ ] **Step 3: Implement** model, builder, validation and vocabulary.
- [ ] **Step 4: Run** `cargo test -p nlqe-schema` + clippy — expect PASS.
- [ ] **Step 5: Commit** `"Add schema model"`.

---

### Task 8: `nlqe-ir` Query IR, validation, printer

**Files:**
- Create: `crates/nlqe-ir/Cargo.toml` (dep: `nlqe-core` only), `src/lib.rs`, `src/plan.rs`, `src/validate.rs`, `src/print.rs`

**Interfaces:**
- Consumes: ids, `CompareOp`, `TextOp`, `AggregateFn`, `Direction`, `TimeUnit`, `Date`, `DateTime`, IR diagnostic codes.
- Produces:
  - `BindingId(pub u32)`, `ColumnId(pub u32)`, `FieldRef { pub binding: BindingId, pub field: FieldId }`.
  - `Value { Null, Bool(bool), Int(i64), Float(f64), Decimal(String), String(String), Date(Date), DateTime(DateTime) }` (`PartialEq` only).
  - `Expr { Field(FieldRef), Column(ColumnId), Literal(Value), Compare { op: CompareOp, left: Box<Expr>, right: Box<Expr> }, And(Vec<Expr>), Or(Vec<Expr>), Not(Box<Expr>), TextMatch { op: TextOp, case_sensitive: bool, input: Box<Expr>, pattern: String }, InList { input: Box<Expr>, values: Vec<Value> }, IsNull(Box<Expr>), DateTrunc { unit: TimeUnit, input: Box<Expr> } }`.
  - `NamedExpr { pub column: ColumnId, pub name: String, pub expr: Expr }`; `AggregateExpr { pub column: ColumnId, pub name: String, pub func: AggregateFn, pub arg: Option<Expr>, pub distinct: bool }`; `SortKey { pub expr: Expr, pub direction: Direction }`; `JoinKind { Inner, LeftOuter }`.
  - `Plan` exactly as spec §6.6 (`Scan { entity, binding }`, `Filter`, `Join { left, right, relationship, kind }`, `Aggregate { input, group_by: Vec<NamedExpr>, aggregates: Vec<AggregateExpr> }`, `Project { input, columns: Vec<NamedExpr> }`, `Sort { input, keys: Vec<SortKey> }`, `Limit { input, count: u64, offset: u64 }`).
  - `OutputColumn { pub column: ColumnId, pub label: String }`; `QueryIr { pub root: Plan, pub output: Vec<OutputColumn> }`.
  - `pub fn validate(ir: &QueryIr) -> Vec<Diagnostic>`.
  - `trait NameResolver { fn entity(&self, EntityId) -> String; fn field(&self, FieldId) -> String; fn relationship(&self, RelationshipId) -> String; }`; `struct RawNames;` (prints `e0`, `f3`, `r1`); `pub fn print_ir(ir: &QueryIr, names: &dyn NameResolver) -> String`.

Scope rules for validation (bottom-up): `Scan` exposes its binding; `Filter`/`Sort`/`Limit` pass scope through and check their expressions against it; `Join` exposes the union; `Aggregate` checks inputs against the input scope and then exposes **only** its own columns (no bindings); `Project` likewise exposes only its columns. Errors: I001 `Column` not in scope (including `output`); I002 `Field` binding not in scope; I003 a `ColumnId` defined twice anywhere; I004 `Limit.count == 0`; I005 empty `And`/`Or`; I006 a `BindingId` scanned twice; I007 `Sum/Avg/Min/Max` with `arg: None`.

Printer: tree as in spec §6.6, children indented two spaces, `Join` children = left then right. Exprs: field `b{n}.{field name}`, column `c{n}`, compare `(l op r)` with ops `= != > >= < <=`, `(a and b)`, `(a or b)`, `not x`, text match `contains(x, "p")` (+ `/i` suffix when case-insensitive), `x in [v, …]`, `x is null`, `trunc(month, x)`, aggregates `sum(x)` / `count(*)` when `arg` is `None` / `count(distinct x)`, strings double-quoted, `Float` via `{}`, dates/datetimes via `Display`. After the tree, if `output` non-empty: `Output c0 as "label", c1 as "label"`. Trailing `\n`.

- [ ] **Step 1: Write failing tests** in `validate.rs` and `print.rs` (reference question 3 with `RawNames`; entities: order=e1, product=e2; fields: order_line.amount=f9, product.name=f6; relationship r0):

```rust
fn q3() -> QueryIr {
    let (b0, b1) = (BindingId(0), BindingId(1));
    QueryIr {
        root: Plan::Limit { count: 5, offset: 0, input: Box::new(Plan::Sort {
            keys: vec![SortKey { expr: Expr::Column(ColumnId(1)), direction: Direction::Desc }],
            input: Box::new(Plan::Aggregate {
                group_by: vec![NamedExpr { column: ColumnId(0), name: "product".into(), expr: Expr::Field(FieldRef { binding: b1, field: FieldId(6) }) }],
                aggregates: vec![AggregateExpr { column: ColumnId(1), name: "total sales".into(), func: AggregateFn::Sum, arg: Some(Expr::Field(FieldRef { binding: b0, field: FieldId(9) })), distinct: false }],
                input: Box::new(Plan::Join { kind: JoinKind::Inner, relationship: RelationshipId(0),
                    left: Box::new(Plan::Scan { entity: EntityId(1), binding: b0 }),
                    right: Box::new(Plan::Scan { entity: EntityId(2), binding: b1 }) }) }) }) },
        output: vec![OutputColumn { column: ColumnId(0), label: "product".into() }, OutputColumn { column: ColumnId(1), label: "total sales".into() }],
    }
}
#[test] fn q3_valid_and_printed() {
    assert!(validate(&q3()).is_empty());
    assert_eq!(print_ir(&q3(), &RawNames),
"Limit 5
  Sort [c1 desc]
    Aggregate group=[c0: b1.f6] aggs=[c1: sum(b0.f9)]
      Join inner via r0
        Scan e1 as b0
        Scan e2 as b1
Output c0 as \"product\", c1 as \"total sales\"
");
}
#[test] fn aggregate_hides_bindings() {
    let mut ir = q3();
    if let Plan::Limit { input, .. } = &mut ir.root { if let Plan::Sort { keys, .. } = input.as_mut() {
        keys[0].expr = Expr::Field(FieldRef { binding: BindingId(0), field: FieldId(9) }); } }
    assert_eq!(validate(&ir)[0].code, DiagnosticCode::UnboundBinding);
}
```

Plus one test per remaining code: unknown output column (I001), duplicate column (I003), `count: 0` (I004), `Expr::And(vec![])` in a Filter (I005), same binding scanned twice in a Join (I006), `Sum` with `arg: None` (I007); and `Filter` printing `Filter ((b0.f3 > 100) and not (b0.f4 = "cancelled"))`.

- [ ] **Step 2: Run** `cargo test -p nlqe-ir` — expect compile failure.
- [ ] **Step 3: Implement** plan types, `validate`, `print_ir`.
- [ ] **Step 4: Run** `cargo test -p nlqe-ir` + clippy; also `cargo tree -p nlqe-ir` shows only `nlqe-core` — expect PASS.
- [ ] **Step 5: Commit** `"Add query IR"`.

---

### Task 9: `nlqe-semantic` contract + reference-question contract tests

**Files:**
- Create: `crates/nlqe-semantic/Cargo.toml` (deps: core, lexer, parser, schema, ir), `src/lib.rs`, `src/names.rs`
- Test: `crates/nlqe-semantic/tests/support/shop.rs`, `crates/nlqe-semantic/tests/contract.rs`

**Interfaces:**
- Consumes: everything above.
- Produces:
  - `AnalysisContext { pub now: DateTime, pub utc_offset_minutes: i32 }`.
  - `IrNodePath(pub Vec<u32>)` — child indices from the IR root (Join: 0 = left, 1 = right; unary nodes: 0).
  - `Analysis { pub ir: QueryIr, pub provenance: Vec<(IrNodePath, Span)> }`.
  - `pub fn analyze(ast: &QueryAst, schema: &Schema, ctx: &AnalysisContext) -> Outcome<Analysis>` — returns `Outcome::fail` with one `Unsupported` (NLQ-M001) error spanning `ast.span`. Doc comment states the ambiguity contract from spec §6.7.
  - `SchemaNames<'a>(pub &'a Schema)` implementing `nlqe_ir::NameResolver` (entity → entity name, field → field name, relationship → relationship name).

`shop.rs` builds the sample schema: entities `customer` (id, name, city at path `address.city`, `default_display` name+city), `order` (id, customer_id, amount Decimal, status String with known value `cancelled`→`"cancelled"`, placed_at DateTime as `default_date`), `product` (id, name, category), `order_line` (id, order_id, product_id, quantity Integer, amount Decimal with synonym `sales`); relationships `placed` (order.customer_id → customer.id, ManyToOne, synonym `bought`), `contains` (order_line.order_id → order.id, ManyToOne), `of_product` (order_line.product_id → product.id, ManyToOne).

- [ ] **Step 1: Write failing tests** in `contract.rs`:
  - `analyze_is_explicitly_unsupported`: `analyze(..)` → `value.is_none()`, single diagnostic with code `Unsupported`.
  - `shop_schema_builds_cleanly`: `build()` has no errors; `entity_by_name("orders")` is `order`; `vocabulary()` contains phrase `["sales"]` targeting `order_line.amount`.
  - For each reference question 1–6: `qN_ast()` (hand-built `QueryAst`) and `qN_ir(&Schema)` (hand-built `QueryIr` using ids looked up by name from the shop schema). Assert `validate(&ir).is_empty()` and exact `print_ir(&ir, &SchemaNames(&schema))` text, and that `print_ast(&ast)` is non-empty and starts with `Query `. Pinned IR texts:

```text
q1  show all customers in Lisbon
Project [c0: b0.name, c1: b0.city]
  Filter (b0.city = "Lisbon")
    Scan customer as b0
Output c0 as "name", c1 as "city"

q2  how many orders were placed last month   (ctx.now = 2026-12-11T10:00:00Z, offset 0)
Aggregate group=[] aggs=[c0: count(*)]
  Filter ((b0.placed_at >= 2026-11-01T00:00:00Z) and (b0.placed_at < 2026-12-01T00:00:00Z))
    Scan order as b0
Output c0 as "count"

q4  average order amount per customer city
Aggregate group=[c0: b1.city] aggs=[c1: avg(b0.amount)]
  Join inner via placed
    Scan order as b0
    Scan customer as b1
Output c0 as "city", c1 as "average amount"

q5  orders over 100 and not cancelled sorted by date descending
Sort [b0.placed_at desc]
  Filter ((b0.amount > 100) and not (b0.status = "cancelled"))
    Scan order as b0

q6  customers who placed more than 3 orders
Project [c3: c2]
  Filter (c1 > 3)
    Aggregate group=[c0: b0.id, c2: b0.name] aggs=[c1: count(b1.id)]
      Join inner via placed
        Scan customer as b0
        Scan order as b1
Output c3 as "name"
```

  q3 is Task 8's tree over the shop schema with names (`Join` of `order_line` and `product` via `of_product`, `sum(b0.amount)`). q6 groups by `name` too because an `Aggregate` hides its input bindings, so the `Project` can only see aggregate columns.

- [ ] **Step 2: Run** `cargo test -p nlqe-semantic` — expect compile failure.
- [ ] **Step 3: Implement** `lib.rs`, `names.rs`, `shop.rs`, and the six AST/IR fixtures.
- [ ] **Step 4: Run** `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings` — expect all PASS.
- [ ] **Step 5: Commit** `"Add semantic contract and reference tests"`.
