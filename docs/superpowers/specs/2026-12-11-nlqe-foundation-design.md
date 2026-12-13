# NLQE Foundation — Design

Date: 2026-12-11
Status: approved; implemented as the MVP (wave 1). The direction beyond the MVP
is in [docs/roadmap.md](../../roadmap.md).

## 1. Intent

NLQE is a Rust engine that translates controlled English questions into
executable queries against a structured data source, deterministically and
with no AI/ML of any kind. It is meant to sit in front of real data; the first
backend is **MongoDB** (queries become aggregation pipelines), and other
backends (e.g. SQL) must remain possible without touching the language side.

This document covers the **foundation step only**: the workspace, crate
boundaries, and the core data structures and contracts — token model, lexical
categories, grammar representation, AST, schema model, Query IR, diagnostics —
implemented as a small, compilable, unit-tested base. The parsing algorithm,
semantic resolution, planning, MongoDB execution and CLI are later steps; their
contracts are described here so the foundation is shaped for them.

## 2. Goals, non-goals, anti-goals

**Goals (this step)**
- Cargo workspace with clearly separated crates and an acyclic dependency graph.
- Working tokenizer + normalizer and lexicon-based classification (real code).
- Data types for grammar, AST, schema, Query IR, diagnostics, with validation
  where the type alone can't enforce correctness.
- "Contract tests": hand-built AST and IR values for the reference questions
  (§9) proving the models can express the initial scope.

**Non-goals (this step)**
- The parsing algorithm, semantic analysis, planner, MongoDB connector,
  executor, CLI. (Crates for these are not created yet.)
- Schema file format / loading (schemas are built in code for now).
- Write operations (insert/update/delete) — NLQE is read-only. *(my call)*
- Multiple languages, subqueries, window functions, conversational follow-ups.

**Anti-goals — failure even if it "works"**
- Any probabilistic or learned component.
- Silently picking one interpretation when several are valid. Ambiguity is
  always surfaced as a diagnostic with the alternatives.
- The IR containing English words, SQL fragments, or MongoDB operators.
- Nondeterminism: iterating `HashMap`s into output, reading the system clock
  inside a stage, locale-dependent behavior.

## 3. Constraints

- Rust stable (edition 2024), workspace layout.
- **Zero external dependencies in the foundation.** `serde` (optional feature)
  and the `mongodb` driver arrive in later steps, confined to the crates that
  need them.
- Every stage is a pure function of its inputs (text, lexicon, schema, and an
  explicit context carrying `now` and timezone).
- Every stage output is inspectable: `Debug` on all types plus a stable,
  human-readable pretty-printer for AST and IR (used by tests and later the CLI).

## 4. Approaches considered (Query IR shape)

| | Approach | Trade-off |
|---|---|---|
| **A (chosen)** | Tree of logical operators (`Scan`, `Filter`, `Join`, `Aggregate`, `Project`, `Sort`, `Limit`) over typed expressions | Planner must lower the tree; but it is vendor-neutral, lowers cleanly to a Mongo pipeline (post-order walk) and to SQL, and multi-step queries (filter → group → filter) need no special cases. |
| B | Ordered list of Mongo-like stages | Trivial for MongoDB, but bakes in one vendor's model; a SQL backend would have to reconstruct structure. Violates IR neutrality. |
| C | One flat query struct (source, filters, groups, …) | Simplest, but cannot express multi-step queries; would be rewritten quickly. |

Chosen: **A**, by the user, for vendor neutrality and expressiveness.

## 5. Pipeline and crates

```
text ──lexer──▶ TokenStream ──lexer(classify)──▶ LexLattice ──parser──▶ AST
     ──semantic(+schema, context)──▶ Query IR ──planner(+schema)──▶ backend plan
     ──executor/connector──▶ results + explanation
```

| Crate | Responsibility | Depends on | This step |
|---|---|---|---|
| `nlqe-core` | Spans, ids (`EntityId`, `FieldId`, `RelationshipId`), `Diagnostic`, `Outcome<T>`, shared value/temporal primitives | — | yes |
| `nlqe-lexer` | Tokenization, normalization, `Lexicon`, classification into a lattice of candidate categories | core | yes |
| `nlqe-parser` | Grammar representation (CFG as data), AST types, (later) the chart parser | core, lexer | types + grammar validation |
| `nlqe-schema` | Semantic schema model, builder, validation, vocabulary export | core | yes |
| `nlqe-ir` | Query IR, structural validation, pretty-printer | core | yes |
| `nlqe-semantic` | AST + schema + context → IR; entity/attribute resolution; ambiguity detection | core, parser, schema, ir | contract only |
| `nlqe-planner` | Schema-aware IR validation, IR → backend plan | core, ir, schema | later |
| `nlqe-connector-mongodb` | Lower to aggregation pipeline, execute | planner, `mongodb` | later |
| `nlqe-executor` | Orchestrates the pipeline; results + explanation | all above | later |
| `nlqe-cli` | CLI; dumps every stage | executor | later |

Key boundary rules:
- `nlqe-ir` does **not** depend on lexer, parser or schema. It refers to schema
  objects only through the opaque ids in `nlqe-core`.
- `nlqe-lexer` does **not** depend on schema. Domain vocabulary reaches it as
  plain data (§6.2).
- Links from IR back to source text ("provenance", for explanations) live in a
  side table produced by `nlqe-semantic`, not inside IR nodes.

## 6. Data structures

Sketches below fix shape and intent; exact field names and helper methods are
left to the builder.

### 6.1 Core (`nlqe-core`)

```rust
pub struct Span { pub start: usize, pub end: usize }        // byte offsets into the original input
pub struct EntityId(u32); pub struct FieldId(u32); pub struct RelationshipId(u32);

pub enum Severity { Error, Warning, Note }
pub enum Stage { Lexer, Parser, Semantic, Schema, Ir, Planner, Executor }

pub struct Diagnostic {
    pub code: DiagnosticCode,      // stable, e.g. "NLQ-P001"; one range per stage
    pub severity: Severity,
    pub stage: Stage,
    pub message: String,
    pub span: Option<Span>,
    pub labels: Vec<(Span, String)>,
    pub notes: Vec<String>,
    pub suggestions: Vec<String>,          // e.g. "did you mean 'customer'?"
    pub alternatives: Vec<Alternative>,    // non-empty ⇔ this is an ambiguity
}
pub struct Alternative { pub description: String, pub span: Option<Span> }

/// Every stage returns this: value may be present alongside warnings.
/// value == None ⇒ at least one Error diagnostic.
pub struct Outcome<T> { pub value: Option<T>, pub diagnostics: Vec<Diagnostic> }
```

`Diagnostic` implements `Display` and a renderer that underlines the span in
the source text. Codes are an enum per stage converting to stable strings, so
tests assert on codes, not messages.

### 6.2 Tokens and lexical categories (`nlqe-lexer`)

```rust
pub enum TokenKind { Word, Number, Quoted, Symbol, Punct }
pub struct Token { pub kind: TokenKind, pub text: String /* original */, pub norm: String, pub span: Span }
```

Normalization: Unicode lowercase, collapse whitespace, strip trailing `?`/`.`,
keep quoted strings verbatim (case preserved), parse numbers including
decimals and thousands separators (`1,000`), recognize symbols `> >= < <= = !=`
and ISO dates (`2026-01-31`) as single tokens. Contractions ("don't") expand
via lexicon. No stemming algorithm: inflected forms are listed in the lexicon
(deterministic, inspectable). *(my call)*

```rust
pub enum LexCategory {
    Determiner, Quantifier,                    // the/a ; all/every/each/any
    QuestionWord, Command,                     // what/which/how many ; show/list/find/give
    Comparison(CompareOp),                     // "greater than", "at least", "over", ">", "contains"
    Logical(LogicalOp),                        // and/or/not/but
    Aggregate(AggregateFn),                    // count/total/sum/average/min/max
    Superlative(Direction),                    // highest/top/most ; lowest/bottom/least
    OrderMarker, Direction(Direction),         // "sorted by"/"ordered by" ; asc/desc
    GroupMarker,                               // by/per/for each
    LimitMarker,                               // top/first/limit
    Preposition(Prep),                         // of/in/with/from/for/on/at/between
    Relative,                                  // who/that/which/whose/where
    Auxiliary,                                 // is/are/was/were/have/has/did
    Temporal(TemporalWord),                    // today/yesterday/last/next/ago/day/week/month/year/since/before/after
    Number, Literal, Date,
    Term(TermRef),                             // domain vocabulary (entity/field/relationship/value), opaque to the lexer
    Content,                                   // open-class word not in the lexicon
}
```

Shared vocabulary types — `CompareOp`, `LogicalOp`, `AggregateFn`,
`Direction`, `TimeUnit`, and `TermRef`/`DomainTerm` — are defined in
`nlqe-core`: AST and IR both use the operators, and both lexer and schema use
`TermRef`/`DomainTerm` without depending on each other. *(my call)*

**Lexicon.** A `Lexicon` maps phrases (sequences of normalized words) to one
or more categories. It is assembled from (1) the built-in English function
vocabulary in `nlqe-lexer`, and (2) domain entries supplied as plain data
(`DomainTerm { phrase, term: TermRef }`), which `nlqe-schema` can export from
its names and synonyms. `TermRef` is an opaque id the lexer never interprets.

**Classification → lattice.** Matching is longest-phrase-first, but the output
is a `LexLattice`: for each token position, all candidate `(category, len)`
readings. A word with several readings ("top" = Superlative and LimitMarker;
"order" = Term(entity) and part of "order by") keeps all of them. The parser
prunes by grammar; whatever survives more than one parse becomes an ambiguity
diagnostic. Nothing is discarded by heuristics.

### 6.3 Grammar representation (`nlqe-parser`)

The grammar is **data**: a context-free grammar whose terminals are lexical
category patterns and whose nonterminals are named symbols.

```rust
pub enum Symbol { Terminal(CategoryPattern), NonTerminal(NonTerminalId) }
pub struct Production { pub id: ProductionId, pub lhs: NonTerminalId, pub rhs: Vec<Symbol>, pub action: AstAction }
pub struct Grammar { pub start: NonTerminalId, pub nonterminals: Vec<String>, pub productions: Vec<Production> }
```

`AstAction` names which AST node a completed production builds (a closed
enum, not closures, so the grammar stays inspectable and printable).
`Grammar::validate()` reports undefined, unreachable and non-productive
nonterminals as diagnostics.

**Parsing algorithm (later step): an Earley-style chart parser** over the
lattice. It handles lattice input and ambiguous grammars natively, returns
*all* parses, and makes ambiguity detection exact. *(my call; recursive
descent was rejected because it commits to one reading and hides ambiguity.)*

### 6.4 AST (`nlqe-parser`)

The AST is grammatical: words and their roles, **not** schema objects. Every
node carries a `Span`.

```rust
pub struct QueryAst { pub form: Form /* Command | Question */, pub request: Request, pub span: Span }

pub enum Request {
    List   { target: NounPhrase },
    Count  { target: NounPhrase },
    Measure{ measures: Vec<MeasurePhrase>, target: Option<NounPhrase> },  // "average amount of orders"
}

pub struct NounPhrase {
    pub quantifier: Option<Quantifier>,
    pub head: TermPhrase,                    // "customers", "order date"
    pub modifiers: Vec<Modifier>,
    pub grouping: Vec<AttributePhrase>,      // "per city", "by month"
    pub ordering: Vec<OrderPhrase>,          // "sorted by date descending", "top 5 … by sales"
    pub limit: Option<LimitPhrase>,
    pub span: Span,
}

pub enum Modifier {
    Prepositional { prep: Prep, object: NounPhrase, span: Span },   // "orders of customers in Lisbon"
    Condition(Condition),                                           // "with amount over 100", "who placed more than 3 orders"
    Adjective { word: TermPhrase, span: Span },                     // "cancelled orders"
}

pub enum Condition {
    And(Vec<Condition>), Or(Vec<Condition>), Not(Box<Condition>),
    Compare { subject: Operand, op: CompareOp, object: Operand, span: Span },
    Temporal { subject: Option<AttributePhrase>, expr: TemporalExpr, span: Span },  // "placed last month"
}

pub enum Operand { Attribute(AttributePhrase), Measure(MeasurePhrase), Value(ValueLit) }
pub struct AttributePhrase { pub path: Vec<TermPhrase>, pub span: Span }   // "customer's city" → [customer, city]
pub struct MeasurePhrase { pub func: AggregateFn, pub of: Option<AttributePhrase>, pub span: Span }
pub struct OrderPhrase { pub key: Operand, pub direction: Option<Direction>, pub span: Span }
pub struct TermPhrase { pub words: Vec<String>, pub term: Option<TermRef>, pub span: Span }

pub enum TemporalExpr {
    Absolute(Date),                                       // "2026-01-31", "January 2026"
    Named(NamedPeriod),                                   // today, yesterday, this month
    Relative { amount: u32, unit: TimeUnit, dir: RelDir },// "last 3 months", "2 weeks ago"
    Range { from: Box<TemporalExpr>, to: Box<TemporalExpr> },
    Before(Box<TemporalExpr>), After(Box<TemporalExpr>),
}
```

Relative temporal expressions stay **unresolved** in the AST; turning them
into instants requires `now` and timezone, which is semantic's job.

### 6.5 Schema model (`nlqe-schema`)

Document-aware from the start, vendor-neutral except for the storage name.

```rust
pub struct Schema { pub entities: Vec<Entity>, pub relationships: Vec<Relationship> }

pub struct Entity {
    pub id: EntityId, pub name: String, pub plural: String, pub synonyms: Vec<String>,
    pub storage_name: String,           // collection/table name
    pub fields: Vec<Field>, pub identity: FieldId,
    pub default_display: Vec<FieldId>,  // what "show customers" projects
}

pub struct Field {
    pub id: FieldId, pub name: String, pub synonyms: Vec<String>,
    pub path: FieldPath,                // ["address", "city"] for nested documents
    pub data_type: DataType,
    pub known_values: Vec<KnownValue>,  // "cancelled" → status = "cancelled"; enables "cancelled orders"
    pub temporal_role: Option<TemporalRole>, // marks the default date field for "placed last month"
}

pub enum DataType { String, Integer, Float, Decimal, Boolean, Date, DateTime, Identifier, Array(Box<DataType>) }

pub struct Relationship {
    pub id: RelationshipId, pub name: String, pub synonyms: Vec<String>,  // "placed", "bought"
    pub from: (EntityId, FieldId), pub to: (EntityId, FieldId), pub cardinality: Cardinality,
}
```

- Built through `SchemaBuilder`; `build()` returns `Outcome<Schema>`.
- Validation: unique entity/field names, ids consistent, relationship ends
  exist and types are compatible, `identity` exists. Synonym collisions
  (same phrase naming two things) are **allowed** but recorded so the
  semantic stage can report an ambiguity when the phrase is actually used.
- `Schema::vocabulary()` exports `DomainTerm`s for the lexicon.
- Ids are assigned densely in declaration order, so builds are deterministic.

### 6.6 Query IR (`nlqe-ir`)

```rust
pub struct QueryIr { pub root: Plan, pub output: Vec<OutputColumn> }

pub enum Plan {
    Scan      { entity: EntityId, binding: BindingId },
    Filter    { input: Box<Plan>, predicate: Expr },
    Join      { left: Box<Plan>, right: Box<Plan>, relationship: RelationshipId, kind: JoinKind /* Inner | LeftOuter */ },
    Aggregate { input: Box<Plan>, group_by: Vec<NamedExpr>, aggregates: Vec<AggregateExpr> },
    Project   { input: Box<Plan>, columns: Vec<NamedExpr> },
    Sort      { input: Box<Plan>, keys: Vec<SortKey> },
    Limit     { input: Box<Plan>, count: u64, offset: u64 },
}

pub enum Expr {
    Field(FieldRef /* { binding, field: FieldId } */),
    Column(ColumnId),                             // output of an Aggregate/Project upstream
    Literal(Value),
    Compare { op: CompareOp, left: Box<Expr>, right: Box<Expr> },
    And(Vec<Expr>), Or(Vec<Expr>), Not(Box<Expr>),
    TextMatch { kind: TextMatchKind /* Contains|StartsWith|EndsWith|Equals */, case_sensitive: bool, input: Box<Expr>, pattern: String },
    InList { input: Box<Expr>, values: Vec<Value> },
    IsNull(Box<Expr>),
    DateTrunc { unit: TimeUnit, input: Box<Expr> },  // "by month"
}

pub struct AggregateExpr { pub column: ColumnId, pub func: AggregateFn, pub arg: Option<Expr>, pub distinct: bool }
pub enum Value { Null, Bool(bool), Int(i64), Float(f64), Decimal(String), String(String), Date(Date), DateTime(DateTime) }
```

- `BindingId` distinguishes two scans of the same entity (needed for joins).
- All temporal values in the IR are **absolute**: semantic resolves
  "last month" into a range of `DateTime`s using the injected clock.
- `Date`/`DateTime` are minimal value types in `nlqe-core` (civil date +
  UTC instant), with no chrono dependency. *(my call)*
- `Value` holds `f64`, so it implements `PartialEq` but not `Eq`/`Hash`.
- `ir::validate(&QueryIr)` performs **structural** checks needing no schema:
  every `Column` refers to a column produced upstream, bindings are in scope,
  aliases are unique, `Limit.count > 0`. Type checks against the schema are
  the planner's job.
- `ir::pretty(&QueryIr)` produces a stable indented text form, e.g.

```
Limit 5
  Sort [c1 desc]
    Aggregate group=[product.name as c0] aggs=[sum(order.amount) as c1]
      Join inner via order_product
        Scan order as b0
        Scan product as b1
```

### 6.7 Semantic contract (`nlqe-semantic`, interface only)

```rust
pub struct AnalysisContext { pub now: DateTime, pub timezone_offset_minutes: i32 }
pub struct Analysis { pub ir: QueryIr, pub provenance: Vec<(IrNodePath, Span)> }
pub fn analyze(ast: &QueryAst, schema: &Schema, ctx: &AnalysisContext) -> Outcome<Analysis>;
```

In this step `analyze` returns an `Unsupported` error diagnostic. The
contract fixes that ambiguity (two entities match a phrase, two join paths
exist, etc.) is reported as a diagnostic with `alternatives`, never resolved
by preference order.

## 7. Determinism rules

- Only `Vec`/`BTreeMap` in anything that reaches output; no `HashMap`
  iteration order in results.
- No clock or environment reads inside stages; `now` comes via context.
- Lexicon conflicts are resolved by longest match then by **keeping all**
  readings — never by insertion order.
- Ids assigned in declaration order.

## 8. Testing (this step)

Unit tests per crate:
- **core:** diagnostic rendering with spans; `Outcome` invariants.
- **lexer:** spans map back to the input; numbers/decimals/thousands; quoted
  strings keep case; symbols; ISO dates; multi-word longest match ("greater
  than or equal to"); a word with two readings yields two lattice candidates;
  unknown words become `Content`.
- **parser:** `Grammar::validate` catches undefined / unreachable /
  non-productive symbols; a small sample grammar validates cleanly.
- **schema:** duplicate names, dangling relationships, missing identity →
  coded errors; synonym collisions recorded; vocabulary export is stable.
- **ir:** validation catches dangling `Column`/binding refs; pretty-printer
  output asserted as exact text.
- **contract tests:** for each reference question in §9, a hand-built AST
  value and a hand-built IR value over a sample `shop` schema (customers,
  orders, products, order lines) that validate and pretty-print as expected.

## 9. Reference questions (scope anchors)

1. `show all customers in Lisbon` — selection + filter
2. `how many orders were placed last month` — count + relative date
3. `top 5 products by total sales` — join + group + sum + sort + limit
4. `average order amount per customer city` — join + group + avg
5. `orders over 100 and not cancelled sorted by date descending` — logic + known value + sort
6. `customers who placed more than 3 orders` — join + group + post-aggregate filter

## 10. Left to the builder

- Exact names of fields, helper methods, module layout inside each crate.
- Concrete diagnostic code numbering (within the per-stage ranges).
- The contents of the built-in English lexicon beyond what §6.2 and §9 need.
- Licence and CI setup.
