//! Pipeline orchestration and rendering.

use nlqe_connector_mongodb::{MongoPipeline, lower};
use nlqe_core::Diagnostic;
use nlqe_ir::{QueryIr, print_ir};
use nlqe_lexer::{LexLattice, Lexicon, Token, classify, tokenize};
use nlqe_parser::{QueryAst, mvp_grammar, parse, print_ast};
use nlqe_schema::Schema;
use nlqe_semantic::{AnalysisContext, SchemaNames, analyze};

/// Everything each stage produced for one question.
#[derive(Debug, Clone)]
pub struct Report {
    pub source: String,
    pub tokens: Vec<Token>,
    pub lattice: Option<LexLattice>,
    pub ast: Option<QueryAst>,
    pub ir: Option<QueryIr>,
    pub pipeline: Option<MongoPipeline>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Runs every stage while the previous one produced a value without errors.
pub fn run(question: &str, schema: &Schema, ctx: &AnalysisContext) -> Report {
    let mut r = Report {
        source: question.to_string(),
        tokens: Vec::new(),
        lattice: None,
        ast: None,
        ir: None,
        pipeline: None,
        diagnostics: Vec::new(),
    };
    let toks = tokenize(question);
    let failed = toks.has_errors();
    r.tokens = toks.value.unwrap_or_default();
    r.diagnostics.extend(toks.diagnostics);
    if failed {
        return r;
    }

    let mut lexicon = Lexicon::english();
    lexicon.add_domain_terms(schema.vocabulary());
    let lattice = classify(r.tokens.clone(), &lexicon);

    let grammar = mvp_grammar();
    let ast = parse(&lattice, &grammar, question);
    r.lattice = Some(lattice);
    r.diagnostics.extend(ast.diagnostics);
    let Some(ast) = ast.value else { return r };

    let analysis = analyze(&ast, schema, ctx);
    r.ast = Some(ast);
    r.diagnostics.extend(analysis.diagnostics);
    let Some(analysis) = analysis.value else { return r };

    let pipeline = lower(&analysis.ir, schema);
    r.ir = Some(analysis.ir);
    r.diagnostics.extend(pipeline.diagnostics);
    r.pipeline = pipeline.value;
    r
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Tokens,
    Ast,
    Ir,
    Mongo,
}

impl Section {
    pub fn parse(s: &str) -> Option<Section> {
        match s {
            "tokens" => Some(Section::Tokens),
            "ast" => Some(Section::Ast),
            "ir" => Some(Section::Ir),
            "mongo" | "mongodb" => Some(Section::Mongo),
            _ => None,
        }
    }
}

/// Renders the requested sections that the report has content for.
pub fn render(report: &Report, sections: &[Section], schema: &Schema) -> String {
    let mut out = String::new();
    for s in sections {
        let body = match s {
            Section::Tokens => report.lattice.as_ref().map(tokens),
            Section::Ast => report.ast.as_ref().map(print_ast),
            Section::Ir => report.ir.as_ref().map(|ir| print_ir(ir, &SchemaNames(schema))),
            Section::Mongo => report.pipeline.as_ref().map(MongoPipeline::to_mongosh),
        };
        if let Some(body) = body {
            let title = match s {
                Section::Tokens => "tokens",
                Section::Ast => "ast",
                Section::Ir => "ir",
                Section::Mongo => "mongodb",
            };
            out.push_str(&format!("== {title} ==\n{body}"));
        }
    }
    out
}

fn tokens(l: &LexLattice) -> String {
    let mut out = String::new();
    for (i, t) in l.tokens.iter().enumerate() {
        let readings: Vec<String> = l.readings[i].iter().map(|r| format!("{:?}/{}", r.category, r.len)).collect();
        out.push_str(&format!("{i:>2}  {}  {}\n", t.text, readings.join(", ")));
    }
    out
}
