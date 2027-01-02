//! Canonical text formatting for structured compound process queries.

use super::query::*;

impl ProcessQuery {
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        write_query(self, &mut out);
        out
    }
}

fn quote_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn predicate_text(predicate: &ProcessQueryPredicate) -> String {
    match predicate {
        ProcessQueryPredicate::Identity { key } => {
            format!("identity = {}:{}", key.pid(), key.start_token())
        }
        ProcessQueryPredicate::Text { field, op, value } => {
            format!("{} {} {}", field.as_str(), op.symbol(), quote_text(value))
        }
        ProcessQueryPredicate::Number { field, op, value } => {
            format!("{} {} {}", field.as_str(), op.symbol(), value.render())
        }
        ProcessQueryPredicate::Range {
            field,
            lower,
            upper,
        } => format!(
            "{} between {} and {}",
            field.as_str(),
            lower.render(),
            upper.render()
        ),
        ProcessQueryPredicate::Set {
            field,
            negated,
            values,
        } => {
            let rendered: Vec<String> = values
                .iter()
                .map(|literal| match literal {
                    QueryLiteral::Text(value) => quote_text(value),
                    QueryLiteral::Number(value) => value.render(),
                })
                .collect();
            format!(
                "{} {}in ({})",
                field.as_str(),
                if *negated { "not " } else { "" },
                rendered.join(", ")
            )
        }
    }
}

fn write_query(query: &ProcessQuery, out: &mut String) {
    match query {
        ProcessQuery::Predicate { predicate } => out.push_str(&predicate_text(predicate)),
        ProcessQuery::Not { term } => {
            out.push_str("not (");
            write_query(term, out);
            out.push(')');
        }
        ProcessQuery::And { terms } => write_group(out, terms, " and "),
        ProcessQuery::Or { terms } => write_group(out, terms, " or "),
    }
}

fn write_group(out: &mut String, terms: &[ProcessQuery], separator: &str) {
    out.push('(');
    for (index, term) in terms.iter().enumerate() {
        if index > 0 {
            out.push_str(separator);
        }
        write_query(term, out);
    }
    out.push(')');
}
