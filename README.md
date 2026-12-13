# NLQE — Natural Language Query Engine

NLQE translates English questions into executable database queries using
**deterministic** language processing: tokenization, a lexicon, a context-free
grammar, an Earley parser, schema-aware semantic analysis and a vendor-neutral
query IR. It uses **no AI or machine learning** — no LLMs, embeddings or
probabilistic models — and it never silently guesses: unknown words, ambiguous
terms and unsupported constructs are reported as coded diagnostics.

**Where it is going:** NLQE becomes a compiler driven by the *live* database
schema.
- It reads the catalogs of SQLite, PostgreSQL and MariaDB and samples their
  values.
- It infers MongoDB schemas from documents.
- It grounds every word to a real entity and infers join paths.
- It compiles one logical plan to SQL or to an aggregation pipeline: same
  question, same query, always.

See the [roadmap](docs/roadmap.md).

**Today (MVP):** it works over a built-in sample schema and emits MongoDB
aggregation pipelines.

## Try it

```sh
cargo run -q -p nlqe-cli -- "show all orders with amount over 100 sorted by amount desc limit 5"
```

```text
== tokens ==
 0  show  Command/1
 1  all  Quantifier(All)/1
 2  orders  Term(TermRef(1))/1
 ...
== ast ==
Query Command
  List
    NounPhrase "orders" quantifier=All
      Compare Cmp(Gt)
        Attribute "amount"
        Value 100
      OrderBy Desc
        Attribute "amount"
      Limit 5
== ir ==
Project [c0: b0.number, c1: b0.customer name, c2: b0.amount, c3: b0.status]
  Limit 5
    Sort [b0.amount desc]
      Filter (b0.amount > 100)
        Scan order as b0
Output c0 as "number", c1 as "customer name", c2 as "amount", c3 as "status"
== mongodb ==
db.getCollection("orders").aggregate([
  { "$match": { "amount": { "$gt": NumberDecimal("100") } } },
  { "$sort": { "amount": -1 } },
  { "$limit": 5 },
  { "$project": { "_id": 0, "number": "$number", "customer name": "$customer.name", "amount": "$amount", "status": "$status" } }
])
```

The pipeline can be pasted into `mongosh`. Use `--show mongo` (or any of
`tokens,ast,ir,mongo`) to print only some stages. Errors go to stderr with
the offending words underlined; the exit code is 1 on errors, 2 on bad usage.

```text
$ nlqe "show oders"
error[NLQ-M002]: unknown entity 'oders'
  | show oders
  |      ^^^^^
  = help: orders
  = help: order
```

## What it understands (MVP)

```text
show|list|find [all|the] <entity> [with|where <condition>] [sorted by <field> [asc|desc]] [limit N]
how many <entity> [with|where <condition>]

condition := <field> [<comparison>] <value>  combined with and / or / not
comparison := over, greater than, at least, under, less than, at most, is, equals, not equal to,
              contains, starts with, ends with, > >= < <= = !=
value      := 100 | 1,000.50 | "quoted text" | 2026-01-31 | a known value such as cancelled
```

`and` binds tighter than `or`; `not` applies to the condition after it.

### Sample schema (built in)

| Entity | Collection | Fields (path) |
|---|---|---|
| customer / customers | `customers` | id (`_id`), name, city (`address.city`), age |
| order / orders | `orders` | id (`_id`), number, customer name (`customer.name`, synonym *client*), amount (Decimal; *value*, *price*), status (*pending*, *shipped*, *cancelled*/*canceled*), quantity (*units*), city (`shipping.city`) |

## Architecture

```text
text ─lexer─▶ tokens ─lexer─▶ lattice ─parser─▶ AST ─semantic(+schema)─▶ Query IR ─connector─▶ MongoDB pipeline
```

| Crate | Responsibility |
|---|---|
| `nlqe-core` | Spans, ids, diagnostics (`NLQ-*` codes), `Outcome<T>`, shared operators, calendar types |
| `nlqe-lexer` | Tokenizer, normalization, lexicon, lattice of *all* candidate readings |
| `nlqe-parser` | Grammar as data, AST, Earley parser (returns every parse; ambiguity is reported) |
| `nlqe-schema` | Entities, fields (nested paths), relationships, known values, vocabulary, sample schema |
| `nlqe-semantic` | AST + schema → IR; entity/field resolution, value typing, "did you mean" |
| `nlqe-ir` | Tree of logical operators (Scan, Filter, Join, Aggregate, Project, Sort, Limit), validation, printer |
| `nlqe-connector-mongodb` | IR → aggregation pipeline, printed as a `mongosh` command |
| `nlqe-cli` | Runs the pipeline and prints every stage |

Principles: every stage is a pure function returning `Outcome<T>` (value +
diagnostics); the IR knows nothing about English or MongoDB; no external
dependencies; no clock reads outside `main`.

Design: [docs/superpowers/specs/2026-12-11-nlqe-foundation-design.md](docs/superpowers/specs/2026-12-11-nlqe-foundation-design.md) ·
Plan: [docs/superpowers/plans/2026-12-11-nlqe-foundation.md](docs/superpowers/plans/2026-12-11-nlqe-foundation.md)

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Roadmap

Details and success criteria are in [docs/roadmap.md](docs/roadmap.md).

1. **MVP** ✅ (this code).
2. **Catalog reader, schema graph, value index.** Covers SQLite, PostgreSQL
   and MariaDB, plus a made-up seed database. Data sources are reached
   through pluggable connectors configured by address (`--source
   postgres://localhost/seed` or the `nlqe.sources` file). They are local
   for now, and any host works by changing the address.
3. **Lexicon from schema, chart parser, grounding and ranking.** Ranking uses
   fixed, documented rules.
4. **Logical plan, join-path inference, SQL backend, corpus tests.** The
   corpus has 100+ questions with expected rows, checked on SQLite and
   PostgreSQL.
5. **MongoDB schema inference, pipeline backend, Rust pipeline evaluator.**
   The evaluator covers `$match`, `$group`, `$lookup`, `$sort` and `$limit`.
   A `mongodb://` connector cross-checks the results against
   [smongo](https://pypi.org/project/smongo/), run locally.
6. **Browser UI and incremental autocomplete** from the schema grammar.

## License

[MIT](LICENSE)
