//! `nlqe [--show tokens,ast,ir,mongo] "<question>"`

use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use nlqe_cli::{Section, render, run};
use nlqe_core::DateTime;
use nlqe_schema::sample_schema;
use nlqe_semantic::AnalysisContext;

const USAGE: &str = "usage: nlqe [--show tokens,ast,ir,mongo] \"<question>\"

Translates an English question into a MongoDB aggregation pipeline over the
built-in sample schema (customers, orders).

examples:
  nlqe \"show all orders with amount over 100 sorted by amount desc limit 5\"
  nlqe --show mongo \"how many orders where status is cancelled\"";

fn main() -> ExitCode {
    let mut sections = vec![Section::Tokens, Section::Ast, Section::Ir, Section::Mongo];
    let mut question: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--show" => {
                let Some(list) = args.next() else { return usage("--show needs a value") };
                let parsed: Option<Vec<Section>> = list.split(',').map(|s| Section::parse(s.trim())).collect();
                match parsed {
                    Some(s) if !s.is_empty() => sections = s,
                    _ => return usage(&format!("unknown section in '{list}'")),
                }
            }
            a if a.starts_with('-') => return usage(&format!("unknown option '{a}'")),
            _ if question.is_some() => return usage("give the question as a single quoted argument"),
            _ => question = Some(arg),
        }
    }
    let Some(question) = question else { return usage("missing question") };

    // The only clock read in the program; every stage receives it explicitly.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let ctx = AnalysisContext { now: DateTime::from_unix_seconds(now), utc_offset_minutes: 0 };
    let schema = sample_schema();
    let report = run(&question, &schema, &ctx);

    print!("{}", render(&report, &sections, &schema));
    for d in &report.diagnostics {
        eprint!("{}", d.render(&question));
    }
    if report.diagnostics.iter().any(|d| d.is_error()) { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

fn usage(problem: &str) -> ExitCode {
    eprintln!("error: {problem}\n\n{USAGE}");
    ExitCode::from(2)
}
