# NLQE — Vision and Roadmap

## Vision

A deterministic English-to-query compiler, written in Rust with no AI or ML,
driven by the **live database schema**.

- It reads the catalogs of **SQLite, PostgreSQL and MariaDB** (tables, columns,
  types, foreign keys) and **samples values**, so words like *company X* ground
  to real entities.
- For **MongoDB** it infers a schema from sampled documents, including hidden
  references (fields that point at another collection's `_id`).
- A hand-written **chart parser** keeps every reading, ranks them with
  **fixed rules**, and resolves ambiguity and join paths.
- It emits **one logical plan** that compiles to **SQL** or to a **MongoDB
  aggregation pipeline**.
- Same question, same query, always.

The hard part is grounding words to schema entities, inferring joins and
handling ambiguity, so that **only real entities can appear in a query**.

## Success criteria

- A corpus of **100+ questions** on a made-up database, each with an expected
  query and the expected rows.
- SQL results match on **SQLite and PostgreSQL**.
- Pipeline results match through NLQE's **own Rust pipeline evaluator**.
  The same pipelines are cross-checked against **smongo** over the MongoDB
  wire protocol.
- Output is **byte-identical across runs**.
- A **browser page** connects to a source, shows the schema, and suggests
  valid continuations as you type.

## Stack and constraints

- Rust for the engine and a small web server; a plain browser page (no
  frontend framework).
- SQLite, PostgreSQL and MariaDB are available locally.
- MongoDB is covered in two ways that check each other:
  - NLQE's own small Rust evaluator for `$match`, `$group`, `$lookup`, `$sort`
    and `$limit`, which runs in-process;
  - [smongo](https://pypi.org/project/smongo/) (pip, MIT), an embedded MongoDB
    engine that speaks the MongoDB wire protocol, started locally with
    `python -m smongo.wire --port 27018`.
- Cargo crates and pip packages can be installed. The core crates stay
  dependency-free: drivers and `tokio` live only in the connector crates,
  behind Cargo features.
- No Docker, no cloud. Use made-up data only.
- The rules from the MVP still hold:
  - no probabilistic component;
  - no `HashMap` iteration into output;
  - no clock reads inside a stage;
  - the IR stays free of English, SQL and MongoDB syntax.

### Ranking vs. "never guess"

Ranking readings with fixed rules is compatible with the MVP's "never guess
silently" rule only if two conditions hold:

- every rule is written down and deterministic;
- the chosen reading and the rule that chose it are visible in the output.

Readings that the rules cannot separate are still reported as ambiguity
(`NLQ-P007` and its successors).

## Data source connectors

Every data source is reached through a **connector**. A connector is
configured with an **address**, so the same build can point at whatever source
is needed. For now every source runs on the same machine, but nothing in the
engine assumes that. Moving a database to another host should change only the
configuration.

**Connector contract** (a trait in a new `nlqe-source` crate). Every connector
can:
- `describe()`: read the catalog and return it as an `nlqe-schema` `Schema`.
  For MongoDB, the schema is inferred from sampled documents.
- `sample_values(field, limit)`: return values for the value index, in a
  deterministic order.
- `execute(query)`: run the compiled SQL or pipeline and return rows in a
  canonical form, so the corpus tests can compare them.

The engine only sees this trait. The language side and the IR never learn
which kind of source, or which address, is behind it.

**Kinds and addresses:**

| Kind | Example address (local today) | Points elsewhere by changing |
|---|---|---|
| `sqlite` | `sqlite:///path/to/seed.db` | the file path |
| `postgres` | `postgres://user@localhost:5432/seed` | host, port, user, database |
| `mariadb` | `mariadb://user@localhost:3306/seed` | host, port, user, database |
| `mongo-json` | `mongo-json:///path/to/collections/` | the directory of JSON collections |
| `mongodb` | `mongodb://localhost:27018/seed` (smongo) | host, port, database (a real `mongod` or Atlas later) |

`mongo-json` runs pipelines through NLQE's own evaluator: fast, deterministic,
and with no external process, so it is the one the normal test suite uses.
`mongodb` uses the official `mongodb` crate. Today it points at smongo; a real
MongoDB server needs only a different address.

**Configuration:**
- A source can be named on the command line:
  `nlqe --source postgres://localhost/seed "…"`.
- Several sources can be listed in a `nlqe.sources` file in the working
  directory, then chosen by name (`nlqe --source seed-pg "…"`). The browser
  page lists the sources from that file.
- The file uses a simple line format (`name = address`), so no dependency is
  needed to read it.
- **Passwords never go in the address or the file.** Each driver keeps its own
  way of supplying them: `PGPASSWORD`, `~/.pgpass`, `~/.my.cnf`, or an
  environment variable that the source names.

**Implementation:** each connector uses its native Rust driver: `rusqlite`,
`postgres`, `mysql` (which also serves MariaDB) and `mongodb`. A driver and
its runtime stay inside its connector crate. Connectors are added one at a
time, and each can be switched on or off with a Cargo feature. A build
includes only the connectors it needs, and the core builds with none.

## Waves

Wave 1 is done. Waves 2–6 follow the five development sessions of the vision.
Each wave gets its own short spec and plan before it starts.

### Wave 1 — MVP ✅

These pieces already exist:
- Tokenizer and lexical lattice.
- A grammar written as data, with an Earley parser that returns every parse.
- Semantic analysis over a hand-written sample schema.
- A vendor-neutral logical IR (Scan, Filter, Join, Aggregate, Project, Sort,
  Limit).
- Lowering to a MongoDB pipeline.
- A CLI that prints every stage.

There are 85 tests and no external dependencies. See the
[design](superpowers/specs/2026-12-11-nlqe-foundation-design.md) and the
[plan](superpowers/plans/2026-12-11-nlqe-foundation.md).

### Wave 2 — Catalog reader, schema graph, value index (session 1)

- Read table, column, type, primary-key and foreign-key catalogs from SQLite,
  PostgreSQL and MariaDB into `nlqe-schema`. This replaces the hand-written
  `sample_schema()` as the main source.
- **Schema graph:** entities are nodes and foreign keys are edges. Join paths
  are found here later.
- **Value index:** sample the distinct values of text and enumerated columns,
  with deterministic order and limits. This lets *company Acme* resolve to
  `companies.name = 'Acme'`, which generalizes the MVP's `KnownValue`.
- A made-up seed database (SQL scripts) that is identical on all three
  engines, with names that collide on purpose.
- The `nlqe-source` crate with the connector trait, address parsing, the
  `nlqe.sources` file and `--source` (see [Data source connectors](#data-source-connectors)).
  The sqlite, postgres and mariadb connectors implement `describe` and
  `sample_values`; `execute` arrives in wave 4.
- The connectors use native drivers (`rusqlite`, `postgres`, `mysql`), each
  behind its own Cargo feature.

### Wave 3 — Lexicon from schema, chart parser, grounding and ranking (session 2)

- Generate the lexicon from the schema graph and value index:
  - names, plurals and split identifiers (`order_items` → *order items*);
  - sampled values as value terms.
- Extend the Earley/chart parser to the language breadth the corpus needs:
  - grouping (`per city`);
  - measures (`average amount`);
  - top-N and superlatives;
  - known values as adjectives (`cancelled orders`);
  - dates and `IN` lists;
  - possessives and relationship phrases.
- **Grounding:** every content word resolves to a schema element or sampled
  value, or produces a diagnostic. Nothing ungrounded reaches the plan.
- **Ranking:** a fixed, documented rule list orders the competing readings
  (for example: exact match before synonym; value match before free text;
  shorter join path first). The output reports which rule decided and any
  remaining ties.

### Wave 4 — Logical plan, join-path inference, SQL backend, corpus tests (session 3)

- **Join-path inference** over the schema graph:
  - the shortest path wins under the ranking rules;
  - equal-length alternatives are reported as ambiguity.
- Aggregates with post-filters (HAVING).
- `nlqe-connector-sql`: lowers the IR to SQL with per-dialect quoting and
  literals (SQLite, PostgreSQL, MariaDB).
- **Corpus:** 100+ questions over the seed database. Each one stores:
  - the question;
  - the expected plan;
  - the expected SQL;
  - the expected rows.
- The test runner executes the SQL on SQLite and PostgreSQL and compares rows
  in sorted, canonical form. It also checks that two runs give byte-identical
  output.

### Wave 5 — MongoDB schema inference, pipeline backend, Rust evaluator (session 4)

- **Schema inference** from sampled documents:
  - field paths and types, nested documents and arrays;
  - optional fields;
  - **hidden references**, meaning fields whose values match another
    collection's `_id`.
- Extend the pipeline lowering with `$group`, and with `$lookup` plus
  `$unwind` for joins (this removes today's `NLQ-Q001`).
- **`nlqe-mongo-eval`:** an in-process evaluator over JSON documents
  (`$match`, `$group`, `$lookup`, `$sort`, `$limit`, plus the `$project`,
  `$skip`, `$facet` and `$unwind` stages that NLQE emits). It backs the
  `mongo-json` connector.
- **`mongodb` connector** with the official crate, run against smongo on
  `localhost:27018`. It covers `describe` (schema inference from sampled
  documents), `sample_values` and `execute`.
- The seed data is exported as JSON collections and loaded into smongo from
  the same files.
- The corpus pipelines run in three places:
  - **NLQE's evaluator** gives the result that counts toward success. It must
    match the SQL rows. This runs in the normal `cargo test`.
  - **smongo** is a cross-check, run as an opt-in test (an ignored test or
    a feature) because it needs the server running.
  - The evaluator and smongo must give the same rows. A mismatch is
    investigated, because either side can be the one that is wrong: smongo
    implements only a subset of MongoDB and is still in beta.

### Wave 6 — Browser UI and incremental autocomplete (session 5)

- A small HTTP server in Rust:
  - preferably on the standard library, to keep zero dependencies;
  - serves one plain HTML/JS page and a JSON API.
- The page lets you:
  - pick a source from `nlqe.sources` (a SQL database, JSON collections or
    smongo);
  - see the schema graph;
  - type a question and see every stage, the SQL or pipeline, and the rows.
- **Incremental autocomplete:** the Earley chart already knows which
  categories can come next. Those categories are mapped to concrete words from
  the schema grammar, so the page only offers continuations that lead to a
  valid query.

## Later (no wave yet)

- Stable library API and JSON dumps of every stage (`serde` behind a feature).
- Plain-English explanation of a plan.
- MariaDB in the corpus run. It is already read in wave 2; including it in the
  run is optional, because the success criteria name only SQLite and
  PostgreSQL.
