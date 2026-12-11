# NLQE MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A minimal working NLQE: `nlqe "show all orders with amount over 100 sorted by amount desc limit 5"` prints tokens, AST, Query IR and a ready-to-paste `mongosh` aggregation pipeline, over an embedded sample schema. Tasks 1–12 are the MVP; "Future waves" at the end outline what follows.

**Architecture:** Crates under `crates/`, acyclic: `core` ← `lexer` ← `parser`; `core` ← `schema`; `core` ← `ir`; `semantic` (parser, schema, ir); `connector-mongodb` (ir, schema); `cli` depends on all. Every stage returns `Outcome<T>` (value + diagnostics). IR is a tree of logical operators referring to schema objects only via opaque ids from `core`. The MVP language subset is single-entity: selection, filters with AND/OR/NOT, comparisons, sort, limit, count.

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

1. **Non-ASCII input** (`show customers with city "São Paulo"`): spans are byte offsets on char boundaries; caret line aligns by characters; the value reaches the pipeline intact. → Task 1 (render), Task 3 (tokenize), Task 12 (e2e).
2. **Empty / whitespace-only / `?`-only input**: lexer returns ok-empty; parser reports `NLQ-P004`; CLI exits 1 without panicking. → Task 3, Task 9, Task 12.
3. **Typos and wrong-entity fields** (`show oders`, `show orders with age over 3`): `NLQ-M002` with suggestion `orders`; `NLQ-M006` naming the entity. Never a guess. → Task 10.
4. **Characters that are special downstream** (`contains "a.b"`, a literal containing `"` or `\`): regex metacharacters escaped in `$regex`; JSON strings escaped in mongosh output. → Task 11.
5. **Same phrase naming two schema objects** (`city` on both `customer` and `order`; case-variant entity names): the parser keeps both term candidates in one leaf; semantic resolves by target entity, and reports `NLQ-M004` when still ambiguous; case-variant entity names are a duplicate error. → Task 4, Task 7, Task 9, Task 10.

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
| `EmptyQuery` | `NLQ-P004` | Parser |
| `UnexpectedToken` | `NLQ-P005` | Parser |
| `IncompleteQuery` | `NLQ-P006` | Parser |
| `AmbiguousParse` | `NLQ-P007` | Parser |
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
| `UnknownEntity` | `NLQ-M002` | Semantic |
| `NotAnEntity` | `NLQ-M003` | Semantic |
| `AmbiguousTerm` | `NLQ-M004` | Semantic |
| `TypeMismatch` | `NLQ-M005` | Semantic |
| `UnknownField` | `NLQ-M006` | Semantic |
| `UnsupportedPlan` | `NLQ-Q001` | Planner |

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
  - `ValueLit { Number { text: String, span }, Text { text: String, span }, Date { date: Date, span }, Term(TermPhrase) }` — numbers kept as canonical text so the AST stays `Eq`. Quoted literals and unknown (`Content`) words both become `Text` (original token text, case kept).
  - `AttributePhrase { path: Vec<TermPhrase>, span }`; `MeasurePhrase { func: AggregateFn, of: Option<AttributePhrase>, span }`; `OrderPhrase { key: Operand, direction: Option<Direction>, span }`; `LimitPhrase { count: u64, span }`; `TermPhrase { words: Vec<String>, terms: Vec<TermRef>, span }` — `terms` holds **every** schema candidate for the phrase (sorted; empty for unknown words), so a colliding phrase is one AST node and semantic picks by context. (Refinement of the spec's `term: Option<TermRef>`.)
  - `TemporalExpr { Absolute(Date), Month { year: i32, month: u8 }, Year(i32), Named(NamedPeriod), Relative { amount: u32, unit: TimeUnit, dir: RelDir }, Range { from: Box<TemporalExpr>, to: Box<TemporalExpr> }, Before(Box<TemporalExpr>), After(Box<TemporalExpr>) }`; `NamedPeriod { Today, Yesterday, Tomorrow, ThisWeek, ThisMonth, ThisQuarter, ThisYear }`; `RelDir { Last, Next, Ago }`.
  - `pub fn print_ast(ast: &QueryAst) -> String`.

Printer rules: one node per line, children indented two spaces more than parent, spans never printed, `TermPhrase` printed as its words joined by space in double quotes, enum payloads via `Debug`, empty collections omitted, trailing `\n`. Node labels: `Query <Form>`, `List`/`Count`/`Measure`, `NounPhrase "<head>"` (+ ` quantifier=<Q>` if any), `Prepositional <Prep>`, `Adjective "<word>"`, `And`/`Or`/`Not`, `Compare <Relation>`, `Attribute "<a>" . "<b>"`, `Measure <Fn>`, `Value 100` / `Value "Lisbon"` / `Value 2026-01-31` / `Value term "cancelled"`, `Temporal`, `GroupBy`, `OrderBy <Direction|default>`, `Limit <n>`, temporal exprs by `Debug`.

- [ ] **Step 1: Write the failing test** (`ast_print.rs`) for reference question 1, `show all customers in Lisbon`:

```rust
#[test] fn prints_list_with_prepositional_modifier() {
    let s = Span::new(0, 0);
    let tp = |w: &str| TermPhrase { words: vec![w.into()], terms: vec![], span: s };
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

Also add `src/sample.rs` with `pub fn sample_schema() -> Schema` (used by Tasks 10–12; panics if its own build fails) and test `sample_builds_cleanly` (no diagnostics; `collisions()` contains `["city"]`). Sample schema, declaration order:
- `customer` / `customers` / storage `customers`: `id` Identifier `["_id"]` (identity), `name` String `["name"]`, `city` String `["address","city"]`, `age` Integer `["age"]`; default display `name, city`.
- `order` / `orders` / storage `orders`: `id` Identifier `["_id"]` (identity), `number` String `["number"]`, `customer name` String `["customer","name"]` (synonym `client`), `amount` Decimal `["amount"]` (synonyms `value`, `price`), `status` String `["status"]` with known values `pending`, `shipped`, `cancelled` (synonym `canceled`) each stored as the same lowercase word, `quantity` Integer `["quantity"]` (synonym `units`), `city` String `["shipping","city"]`; default display `number, customer name, amount, status`.

- [ ] **Step 2: Run** `cargo test -p nlqe-schema` — expect compile failure.
- [ ] **Step 3: Implement** model, builder, validation, vocabulary and sample.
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

### Task 9: `nlqe-parser` Earley parser, MVP grammar, AST building

**Files:**
- Create: `crates/nlqe-parser/src/earley.rs`, `src/build.rs`, `src/mvp_grammar.rs`; Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `Grammar`, `GrammarBuilder`, `CategoryPattern`, `AstAction` (Task 5), AST + `print_ast` (Task 6), `LexLattice`, `Reading` (Task 4), codes `NLQ-P004..P007`.
- Produces:
  - `pub fn mvp_grammar() -> Grammar` (panics if its own `build` fails).
  - `ParseTree { Node { production: ProductionId, children: Vec<ParseTree>, span: Span }, Leaf { category: LexCategory, words: Vec<String>, text: String, terms: Vec<TermRef>, span: Span } }` (`text` = original source slice).
  - `pub fn parse_trees(lattice: &LexLattice, grammar: &Grammar, max_trees: usize) -> Result<Vec<ParseTree>, Diagnostic>` — all complete parses (up to `max_trees`), in deterministic order; `Err` = P004/P005/P006.
  - `pub fn build_ast(tree: &ParseTree, grammar: &Grammar, source: &str) -> QueryAst`.
  - `pub fn parse(lattice: &LexLattice, grammar: &Grammar, source: &str) -> Outcome<QueryAst>` — `parse_trees` with `max_trees = 16`, build each, dedupe equal ASTs; 1 → ok; >1 → `AmbiguousParse` (P007) with one `Alternative` per AST whose description is `print_ast` output (first 8).

Algorithm: Earley recognizer over the lattice — a terminal at position `i` is scanned from `readings[i]` and advances to `i + len`. Before parsing, all `Term` readings at the same `(start, len)` are merged into one terminal whose `terms` lists every `TermRef` (sorted). ε-productions use the Aycock–Horspool nullable rule. Keep back-pointers per completed item and enumerate derivations depth-first, stopping at `max_trees`. Errors: no tokens → P004; no complete parse → find the furthest position any item reached; if it equals the token count → P006 (span = last token), else P005 with the span of the token at that position and a note `expected one of: …` (sorted, deduplicated terminal patterns predicted there).

AST building: `PassThrough` forwards its single non-ε child; left-recursive `And`/`Or` chains flatten into one `Condition::And/Or` vector; `Compare` with two children (Attr, Value) means `Relation::Cmp(CompareOp::Eq)`; `Content` values become `ValueLit::Text` with original `text`; `Term` values become `ValueLit::Term`. A mismatch between action and children is a programming error (`unreachable!`).

MVP grammar (exact; `<X>` = `Kind(X)`, `<X(..)>` = `Exact`):

```text
Query    -> <Command> NP                                [ListRequest]
Query    -> <QuestionWord(HowMany)> NP                  [CountRequest]
NP       -> QuantOpt Head CondOpt OrderOpt LimitOpt     [NounPhrase]
QuantOpt -> ε | <Quantifier> | <Determiner>             [PassThrough]
Head     -> <Term> | <Content>                          [TermPhrase]
CondOpt  -> ε                                           [PassThrough]
CondOpt  -> <Preposition(With)> Disj | <Relative> Disj  [ConditionModifier]
Disj     -> Disj <Logical(Or)> Conj  [Or]   |  Conj     [PassThrough]
Conj     -> Conj <Logical(And)> Unary [And] |  Unary    [PassThrough]
Unary    -> <Logical(Not)> Unary [Not]      |  Atom     [PassThrough]
Atom     -> Attr <Comparison> Value | Attr Value        [Compare]
Attr     -> <Term> | <Content>                          [AttributePhrase]
Value    -> <Number> | <Literal> | <Date> | <Term> | <Content>   [ValueLiteral]
OrderOpt -> ε  [PassThrough]  |  <OrderMarker> Attr DirOpt  [Ordering]
DirOpt   -> ε | <Direction>                             [PassThrough]
LimitOpt -> ε  [PassThrough]  |  <LimitMarker> <Number>     [Limit]
```

- [ ] **Step 1: Write failing tests** in `earley.rs` (helper `ast(src)` = tokenize → classify with `Lexicon::english()` plus terms `orders`→`TermRef(0)`, `amount`→`TermRef(1)`, `status`→`TermRef(2)`, `cancelled`→`TermRef(3)`, `city`→`TermRef(4)` **and** `TermRef(5)` → `parse` with `mvp_grammar()`):

```rust
#[test] fn full_list_query() {
    let out = ast("show all orders with amount over 100 and status \"cancelled\" sorted by amount desc limit 5");
    assert_eq!(print_ast(&out.value.unwrap()),
"Query Command
  List
    NounPhrase \"orders\" quantifier=All
      And
        Compare Cmp(Gt)
          Attribute \"amount\"
          Value 100
        Compare Cmp(Eq)
          Attribute \"status\"
          Value \"cancelled\"
      OrderBy Desc
        Attribute \"amount\"
      Limit 5
");
}
#[test] fn count_with_where_and_known_value() {
    let p = print_ast(&ast("how many orders where status is cancelled").value.unwrap());
    assert!(p.starts_with("Query Question\n  Count\n"));
    assert!(p.contains("Value term \"cancelled\""));
}
#[test] fn colliding_term_is_one_leaf() {
    let a = ast("show orders with city Lisbon").value.unwrap();
    // exactly one parse; the attribute carries both candidates
    let Request::List { target } = a.request else { panic!() };
    let Modifier::Condition(Condition::Compare { subject: Operand::Attribute(attr), .. }) = &target.modifiers[0] else { panic!() };
    assert_eq!(attr.path[0].terms, [TermRef(4), TermRef(5)]);
}
#[test] fn errors() {
    assert_eq!(ast("").diagnostics[0].code, DiagnosticCode::EmptyQuery);
    assert_eq!(ast("show orders with").diagnostics[0].code, DiagnosticCode::IncompleteQuery);
    let d = &ast("show orders sorted amount").diagnostics[0];
    assert_eq!((d.code, d.span), (DiagnosticCode::UnexpectedToken, Some(Span::new(12, 18))));
}
#[test] fn ambiguous_grammar_yields_all_trees() {
    // S -> A ; A -> <Content> <Content> | B <Content> ; B -> <Content>
    // over "foo bar": parse_trees returns 2 trees
}
```

The last test builds that grammar with `GrammarBuilder` and asserts `parse_trees(..).unwrap().len() == 2`.

- [ ] **Step 2: Run** `cargo test -p nlqe-parser` — expect compile failure.
- [ ] **Step 3: Implement** `earley.rs`, `build.rs`, `mvp_grammar.rs`.
- [ ] **Step 4: Run** `cargo test -p nlqe-parser` + clippy — expect PASS.
- [ ] **Step 5: Commit** `"Add Earley parser and MVP grammar"`.

---

### Task 10: `nlqe-semantic` minimal analysis (AST → IR)

**Files:**
- Create: `crates/nlqe-semantic/Cargo.toml` (deps: core, parser, schema, ir), `src/lib.rs`, `src/analyze.rs`, `src/names.rs`, `src/suggest.rs`

**Interfaces:**
- Consumes: AST (Task 6), `Schema`, `TermTarget`, `sample_schema()` (Task 7), IR + `validate` + `NameResolver` (Task 8), codes `NLQ-M001..M006`.
- Produces:
  - `AnalysisContext { pub now: DateTime, pub utc_offset_minutes: i32 }` (unused by the MVP, kept for dates).
  - `IrNodePath(pub Vec<u32>)`; `Analysis { pub ir: QueryIr, pub provenance: Vec<(IrNodePath, Span)> }` (MVP: `[(root-path-to-Scan, head span)]`).
  - `pub fn analyze(ast: &QueryAst, schema: &Schema, ctx: &AnalysisContext) -> Outcome<Analysis>`.
  - `SchemaNames<'a>(pub &'a Schema)` implementing `NameResolver` (entity/field/relationship → their names).
  - `pub fn suggest(word: &str, candidates: &[&str]) -> Vec<String>` — Levenshtein distance ≤ 2, sorted by (distance, word).

Resolution rules:
- **Target**: head `terms` filtered to `TermTarget::Entity`. None and `terms` empty → M002 `UnknownEntity` (span = head; suggestions = `suggest` over all entity names and plurals). None but `terms` non-empty → M003 `NotAnEntity`. More than one → M004 `AmbiguousTerm` with one alternative per entity.
- **Attribute**: `terms` filtered to `Field`s of the target entity. None → M006 `UnknownField` (message names the entity; suggestions from that entity's field names). More than one → M004.
- **Value** coerced by field type: `Integer` ← number without `.` → `Int`; `Float` ← number → `Float`; `Decimal` ← number → `Decimal(text)`; `String`/`Identifier` ← `Text` → `String`, or a `Term` that is a known value **of this field** → `String(stored)`, or `Text` matching a known value case-insensitively → `String(stored)`; `Date` ← `Date` literal → `Value::Date`; `DateTime` ← `Date` → `DateTime::start_of_day(date, ctx.utc_offset_minutes)`. Anything else → M005 `TypeMismatch` (span = value).
- `Relation::Text(op)` → `Expr::TextMatch { op, case_sensitive: false, pattern }` (string fields only, else M005).
- **IR shape**: `Scan(b0)` → `Filter` (if conditions) → `Sort` (if ordering; default `Asc`) → `Limit` (count, offset 0) → then for `List`: `Project` of `default_display` fields as columns `c0..` named by field name, `output` = same columns/labels; for `Count`: `Aggregate group=[] aggs=[c0: count(*) "count"]`, output `c0 as "count"`, and ordering/limit with `Count` → M001.
- Collect every diagnostic found (do not stop at the first); `value` only when none is an error. Result IR must pass `nlqe_ir::validate` (debug-assert).

- [ ] **Step 1: Write failing tests** in `analyze.rs` (helper `run(src) -> Outcome<Analysis>`: tokenize → classify with english + `sample_schema().vocabulary()` → `parse` with `mvp_grammar()` → `analyze`; `ctx.now = 2026-12-11T00:00:00Z`, offset 0):

```rust
#[test] fn list_query_to_ir() {
    let s = sample_schema();
    let a = run("show all orders with amount over 100 and status \"cancelled\" sorted by amount desc limit 5").value.unwrap();
    assert_eq!(print_ir(&a.ir, &SchemaNames(&s)),
"Project [c0: b0.number, c1: b0.customer name, c2: b0.amount, c3: b0.status]
  Limit 5
    Sort [b0.amount desc]
      Filter ((b0.amount > 100) and (b0.status = \"cancelled\"))
        Scan order as b0
Output c0 as \"number\", c1 as \"customer name\", c2 as \"amount\", c3 as \"status\"
");
}
#[test] fn count_with_known_value() {
    let s = sample_schema();
    let a = run("how many orders where status is canceled").value.unwrap();
    assert_eq!(print_ir(&a.ir, &SchemaNames(&s)),
"Aggregate group=[] aggs=[c0: count(*)]
  Filter (b0.status = \"cancelled\")
    Scan order as b0
Output c0 as \"count\"
");
}
#[test] fn city_resolved_by_target_entity() {
    let s = sample_schema();
    let a = run("show customers with city \"São Paulo\"").value.unwrap();
    assert!(print_ir(&a.ir, &SchemaNames(&s)).contains("Filter (b0.city = \"São Paulo\")"));
}
#[test] fn diagnostics_not_guesses() {
    let d = &run("show oders").diagnostics[0];
    assert_eq!((d.code, d.suggestions.clone()), (DiagnosticCode::UnknownEntity, vec!["order".to_string(), "orders".to_string()]));
    assert_eq!(run("show orders with age over 3").diagnostics[0].code, DiagnosticCode::UnknownField);
    assert_eq!(run("show orders with amount over \"cheap\"").diagnostics[0].code, DiagnosticCode::TypeMismatch);
    assert_eq!(run("how many orders sorted by amount").diagnostics[0].code, DiagnosticCode::Unsupported);
}
```

Plus `ambiguous_synonym_reported`: a test-local schema where two fields of one entity share synonym `value` → `show items with value over 3` yields M004 with 2 alternatives. (`suggest("oders", …)` gives `order` (distance 1) before `orders` (distance 1, then alphabetical) — hence the pinned order.)

- [ ] **Step 2: Run** `cargo test -p nlqe-semantic` — expect compile failure.
- [ ] **Step 3: Implement** `analyze`, `SchemaNames`, `suggest`.
- [ ] **Step 4: Run** `cargo test -p nlqe-semantic` + clippy — expect PASS.
- [ ] **Step 5: Commit** `"Add minimal semantic analysis"`.

---

### Task 11: `nlqe-connector-mongodb` IR → aggregation pipeline (no driver)

**Files:**
- Create: `crates/nlqe-connector-mongodb/Cargo.toml` (deps: core, ir, schema), `src/lib.rs`, `src/json.rs`, `src/lower.rs`

**Interfaces:**
- Consumes: IR (Task 8), `Schema` + `sample_schema()` (Task 7), code `NLQ-Q001`.
- Produces:
  - `Json { Null, Bool(bool), Int(i64), Float(f64), Str(String), Array(Vec<Json>), Object(Vec<(String, Json)>), Shell(String) }` — `Shell` is printed verbatim (`NumberDecimal("100")`, `ISODate("…")`); `fn to_inline(&self) -> String`.
  - `MongoPipeline { pub collection: String, pub stages: Vec<Json> }`; `fn to_mongosh(&self) -> String`.
  - `pub fn lower(ir: &QueryIr, schema: &Schema) -> Outcome<MongoPipeline>`.

Inline format: objects `{ "k": v, "k2": v }` (empty: `{}`), arrays `[a, b]`, strings JSON-escaped (`"` `\` and control chars). `to_mongosh`: `db.getCollection("<collection>").aggregate([` newline, each stage on its own line indented two spaces, comma-separated, then `])` and trailing `\n`.

Lowering (post-order; the tree must contain exactly one `Scan` and no `Join`, else Q001):
- `Scan` → sets collection = entity `storage_name`; fields resolve to dotted `path`.
- `Filter` → `{ "$match": m }`. `m` for `Compare(field|column, literal)`: `Eq` → `{ key: v }`, others → `{ key: { "$gt"|"$gte"|"$lt"|"$lte"|"$ne": v } }` (literal on the left flips the operator); `And` → `{ "$and": [...] }`; `Or` → `{ "$or": [...] }`; `Not(x)` → `{ "$nor": [x] }`; `TextMatch` → `{ key: { "$regex": pattern, "$options": "i" } }` with regex metacharacters `\ ^ $ . | ? * + ( ) [ ] { } /` escaped, `^…` for StartsWith, `…$` for EndsWith; `InList` → `$in`; `IsNull` → `{ key: null }`; any other shape → `{ "$expr": … }` with `"$key"` references.
- `Sort` → `{ "$sort": { key: 1 | -1 } }`; `Limit` → `{ "$skip": n }` (only if offset > 0) then `{ "$limit": n }`.
- `Aggregate` → `{ "$group": { "_id": null | { "cN": "$path" }, "cM": { "$sum": 1 } | { "$sum"|"$avg"|"$min"|"$max": "$path" } } }` (count with arg → `{ "$sum": { "$cond": [{ "$ne": ["$path", null] }, 1, 0] } }`), followed by `{ "$project": { "_id": 0, "cN": "$_id.cN", …, "cM": 1 } }`.
- `Project` → `{ "$project": { "_id": 0, "cN": "$path" } }`. **Shortcut:** when `Project` is the root and `output` lists exactly its columns in order, emit a single `{ "$project": { "_id": 0, "<label>": "$path" } }` and no rename stage.
- `output` (otherwise) → final `{ "$project": { "_id": 0, "<label>": "$cN" } }`. Labels: `.` and a leading `$` replaced by `_`.
- Columns referenced after `Aggregate`/`Project` use key `cN`.
- Values: `Int` → number; `Float` → number (`{}`); `Decimal(s)` → `Shell("NumberDecimal(\"s\")")`; `String` → string; `Bool`; `Null`; `Date` → `Shell("ISODate(\"YYYY-MM-DD\")")`; `DateTime` → `Shell("ISODate(\"…Z\")")`.

- [ ] **Step 1: Write failing tests** in `lower.rs` (IR built by hand over `sample_schema()`, looking ids up by name):

```rust
#[test] fn list_query_pipeline() {
    // IR identical to Task 10's list_query_to_ir
    assert_eq!(lower(&list_ir(), &sample_schema()).value.unwrap().to_mongosh(),
r#"db.getCollection("orders").aggregate([
  { "$match": { "$and": [{ "amount": { "$gt": NumberDecimal("100") } }, { "status": "cancelled" }] } },
  { "$sort": { "amount": -1 } },
  { "$limit": 5 },
  { "$project": { "_id": 0, "number": "$number", "customer name": "$customer.name", "amount": "$amount", "status": "$status" } }
])
"#);
}
#[test] fn count_pipeline() {
    assert_eq!(lower(&count_ir(), &sample_schema()).value.unwrap().to_mongosh(),
r#"db.getCollection("orders").aggregate([
  { "$match": { "status": "cancelled" } },
  { "$group": { "_id": null, "c0": { "$sum": 1 } } },
  { "$project": { "_id": 0, "c0": 1 } },
  { "$project": { "_id": 0, "count": "$c0" } }
])
"#);
}
```

Plus: `not_and_or` (`Not(Or(a, b))` → `{ "$nor": [{ "$or": [...] }] }`); `text_match_escapes` (`Contains "a.b"` → `{ "number": { "$regex": "a\\.b", "$options": "i" } }` in inline output); `string_escaping` (literal `say "hi"\` → `"say \"hi\"\\"`); `join_unsupported` (Q001); `nested_path` (`customer.city` filter key `"address.city"`).

- [ ] **Step 2: Run** `cargo test -p nlqe-connector-mongodb` — expect compile failure.
- [ ] **Step 3: Implement** `json.rs`, `lower.rs`.
- [ ] **Step 4: Run** `cargo test -p nlqe-connector-mongodb` + clippy; `cargo tree -p nlqe-connector-mongodb` lists only workspace crates — expect PASS.
- [ ] **Step 5: Commit** `"Add MongoDB pipeline lowering"`.

---

### Task 12: `nlqe-cli` end to end + README

**Files:**
- Create: `crates/nlqe-cli/Cargo.toml` (`[[bin]] name = "nlqe"`; deps: all workspace crates), `src/lib.rs`, `src/report.rs`, `src/main.rs`, `tests/e2e.rs`
- Create: `README.md`

**Interfaces:**
- Consumes: everything above.
- Produces:
  - `Report { pub source: String, pub tokens: Vec<Token>, pub lattice: Option<LexLattice>, pub ast: Option<QueryAst>, pub ir: Option<QueryIr>, pub pipeline: Option<MongoPipeline>, pub diagnostics: Vec<Diagnostic> }`.
  - `pub fn run(question: &str, schema: &Schema, ctx: &AnalysisContext) -> Report` — runs each stage while the previous produced a value and no errors; collects all diagnostics.
  - `pub enum Section { Tokens, Ast, Ir, Mongo }`; `pub fn render(report: &Report, sections: &[Section], schema: &Schema) -> String` — each present section as `== tokens ==` / `== ast ==` / `== ir ==` / `== mongodb ==` header then content; tokens section: one line per token, `{index:>2}  {text}  {readings as Category/len, comma-separated}`.
  - `main`: usage `nlqe [--show tokens,ast,ir,mongo] "<question>"` (default all sections; `-h/--help` prints usage). Uses `sample_schema()` and `AnalysisContext` built once from `std::time::SystemTime::now()` in `main` only. Report to stdout; each diagnostic `render`ed to stderr. Exit codes: 0 ok, 1 any error diagnostic, 2 usage error.

README (short, for whoever picks the project up next): what NLQE is and is not (no AI/ML), the pipeline diagram from spec §5, crate table, `cargo run -p nlqe-cli -- "show all orders with amount over 100 sorted by amount desc limit 5"` with its output, the supported sentence patterns, the sample schema, links to the spec and this plan, and the "Future waves" list.

- [ ] **Step 1: Write failing tests** in `tests/e2e.rs`:

```rust
fn pipe(q: &str) -> String { run(q, &sample_schema(), &ctx()).pipeline.unwrap().to_mongosh() }
#[test] fn list_end_to_end() { assert_eq!(pipe("show all orders with amount over 100 and status \"cancelled\" sorted by amount desc limit 5"), /* Task 11 list_query_pipeline text */); }
#[test] fn count_end_to_end() { assert_eq!(pipe("How many orders where status is cancelled?"), /* Task 11 count_pipeline text */); }
#[test] fn non_ascii_value_survives() { assert!(pipe("show customers with city \"São Paulo\"").contains(r#"{ "$match": { "address.city": "São Paulo" } }"#)); }
#[test] fn errors_stop_cleanly() {
    let r = run("", &sample_schema(), &ctx());
    assert!(r.pipeline.is_none());
    assert_eq!(r.diagnostics[0].code, DiagnosticCode::EmptyQuery);
    assert_eq!(run("show oders", &sample_schema(), &ctx()).diagnostics[0].code, DiagnosticCode::UnknownEntity);
}
#[test] fn render_has_all_sections() {
    let r = run("show orders", &sample_schema(), &ctx());
    let out = render(&r, &[Section::Tokens, Section::Ast, Section::Ir, Section::Mongo], &sample_schema());
    for h in ["== tokens ==", "== ast ==", "== ir ==", "== mongodb =="] { assert!(out.contains(h)); }
}
```

- [ ] **Step 2: Run** `cargo test -p nlqe-cli` — expect compile failure.
- [ ] **Step 3: Implement** `lib.rs`, `report.rs`, `main.rs`, `README.md`.
- [ ] **Step 4: Run** `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`, then manually `cargo run -q -p nlqe-cli -- "show all orders with amount over 100 sorted by amount desc limit 5"` (exit 0, four sections) and `cargo run -q -p nlqe-cli -- "show oders"; echo $?` (diagnostic with `help: … order`, exit 1).
- [ ] **Step 5: Commit** `"Add CLI and README"`.

---

## Future waves (not part of the MVP; each gets its own spec/plan)

Each wave keeps the architecture in the design doc; nothing in the MVP must be undone.

**Wave 2 — Real execution.** `mongodb` driver + `tokio` confined to `nlqe-connector-mongodb` (feature `driver`); `nlqe --execute --uri <mongodb-uri>` prints results as a table; schema loaded from a JSON file (`serde`, feature-gated); `nlqe-executor` crate takes over orchestration from the CLI.

**Wave 3 — Language breadth (single entity).** Grouping (`per city`, `by month` → `DateTrunc`); measures on fields (`average amount of orders`, `total value per status`); superlatives and top-N (`top 5 orders by amount`); known values as adjectives (`cancelled orders`); absolute and relative dates (`since 2026-01-01`, `last month`, `in the last 30 days`) resolved with `AnalysisContext`; `IN` lists (`status pending or shipped`).

**Wave 4 — Relationships and joins.** Possessives and paths (`customer's city`); relationship verbs (`customers who placed more than 3 orders`); `Join` lowered to `$lookup` + `$unwind`; post-aggregate filters (HAVING); ambiguity when two join paths exist.

**Wave 5 — Robustness and explanations.** Contract tests for the six reference questions of the spec; schema-aware planner validation (type checking of every `Expr`); provenance for every IR node and a plain-English explanation of the query; CLI ambiguity UX (list alternatives, let the user pick); richer "did you mean" (synonyms, plurals).

**Wave 6 — Extensibility.** A SQL backend (proves IR neutrality); `serde` feature for JSON dumps of every stage; stable library API for embedding NLQE in other applications.
