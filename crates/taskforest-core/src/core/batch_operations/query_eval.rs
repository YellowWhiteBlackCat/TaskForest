//! Evaluation and bounded execution for structured compound process queries.

use std::cmp::Ordering;

use super::query::*;
use crate::core::process::ProcessLiveKey;
use crate::core::text::contains_ascii_ci;

impl ProcessQuery {
    pub fn evaluate(&self, row: &ProcessRowSnapshot) -> QueryMatch {
        match self {
            ProcessQuery::Predicate { predicate } => predicate.evaluate(row),
            ProcessQuery::And { terms } => terms
                .iter()
                .map(|term| term.evaluate(row))
                .fold(QueryMatch::Matched, QueryMatch::and),
            ProcessQuery::Or { terms } => terms
                .iter()
                .map(|term| term.evaluate(row))
                .fold(QueryMatch::NotMatched, QueryMatch::or),
            ProcessQuery::Not { term } => term.evaluate(row).not(),
        }
    }
}

fn text_equals(field: ProcessQueryField, left: &str, right: &str) -> bool {
    if field == ProcessQueryField::Status {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

fn text_values(row: &ProcessRowSnapshot, field: ProcessQueryField) -> Option<Vec<&str>> {
    match field {
        ProcessQueryField::Name => Some(vec![row.name.as_str()]),
        ProcessQueryField::Path => row.path.as_deref().map(|value| vec![value]),
        ProcessQueryField::Cmdline => row.cmdline.as_deref().map(|value| vec![value]),
        ProcessQueryField::User => row.user.as_deref().map(|value| vec![value]),
        ProcessQueryField::Status => row.status.map(|status| vec![status_name(status)]),
        ProcessQueryField::Container => row.container.as_deref().map(|value| vec![value]),
        ProcessQueryField::Label => Some(row.labels.iter().map(String::as_str).collect()),
        _ => None,
    }
}

fn numeric_values(row: &ProcessRowSnapshot, field: ProcessQueryField) -> Option<Vec<QueryNumber>> {
    match field {
        ProcessQueryField::Pid => Some(vec![QueryNumber::Integer(i128::from(row.pid))]),
        ProcessQueryField::Port => row.ports.as_ref().map(|ports| {
            ports
                .iter()
                .map(|port| QueryNumber::Integer(i128::from(*port)))
                .collect()
        }),
        ProcessQueryField::Cpu => row
            .cpu_percent
            .filter(|value| value.is_finite())
            .map(|value| vec![QueryNumber::Real(f64::from(value))]),
        ProcessQueryField::Memory => row
            .memory_bytes
            .map(|value| vec![QueryNumber::Integer(i128::from(value))]),
        ProcessQueryField::Threads => row
            .threads
            .map(|value| vec![QueryNumber::Integer(i128::from(value))]),
        ProcessQueryField::Fds => row
            .fds
            .map(|value| vec![QueryNumber::Integer(i128::from(value))]),
        _ => None,
    }
}

fn op_matches(observed: QueryNumber, op: QueryOp, value: QueryNumber) -> bool {
    let Some(ordering) = observed.compare(value) else {
        return false;
    };
    match op {
        QueryOp::Eq => ordering == Ordering::Equal,
        QueryOp::Ne => ordering != Ordering::Equal,
        QueryOp::Lt => ordering == Ordering::Less,
        QueryOp::Le => ordering != Ordering::Greater,
        QueryOp::Gt => ordering == Ordering::Greater,
        QueryOp::Ge => ordering != Ordering::Less,
        QueryOp::Contains => false,
    }
}

impl ProcessQueryPredicate {
    fn evaluate(&self, row: &ProcessRowSnapshot) -> QueryMatch {
        match self {
            ProcessQueryPredicate::Identity { key } => match row.identity {
                Some(identity) if identity == *key => QueryMatch::Matched,
                Some(_) => QueryMatch::NotMatched,
                None => QueryMatch::Unknown,
            },
            ProcessQueryPredicate::Text { field, op, value } => {
                let Some(values) = text_values(row, *field) else {
                    return QueryMatch::Unknown;
                };
                let any_equal = values
                    .iter()
                    .any(|candidate| text_equals(*field, candidate, value));
                let matched = match op {
                    QueryOp::Eq => any_equal,
                    QueryOp::Ne => !any_equal,
                    QueryOp::Contains => values
                        .iter()
                        .any(|candidate| contains_ascii_ci(candidate, value)),
                    _ => false,
                };
                QueryMatch::from_bool(matched)
            }
            ProcessQueryPredicate::Number { field, op, value } => {
                let Some(values) = numeric_values(row, *field) else {
                    return QueryMatch::Unknown;
                };
                let matched = if *op == QueryOp::Ne {
                    !values
                        .iter()
                        .any(|observed| op_matches(*observed, QueryOp::Eq, *value))
                } else {
                    values
                        .iter()
                        .any(|observed| op_matches(*observed, *op, *value))
                };
                QueryMatch::from_bool(matched)
            }
            ProcessQueryPredicate::Range {
                field,
                lower,
                upper,
            } => {
                let Some(values) = numeric_values(row, *field) else {
                    return QueryMatch::Unknown;
                };
                let matched = values.iter().any(|observed| {
                    op_matches(*observed, QueryOp::Ge, *lower)
                        && op_matches(*observed, QueryOp::Le, *upper)
                });
                QueryMatch::from_bool(matched)
            }
            ProcessQueryPredicate::Set {
                field,
                negated,
                values,
            } => {
                let matched = if field.kind() == 0 {
                    let Some(candidates) = text_values(row, *field) else {
                        return QueryMatch::Unknown;
                    };
                    candidates.iter().any(|candidate| {
                        values.iter().any(|literal| match literal {
                            QueryLiteral::Text(value) => text_equals(*field, candidate, value),
                            QueryLiteral::Number(_) => false,
                        })
                    })
                } else {
                    let Some(observations) = numeric_values(row, *field) else {
                        return QueryMatch::Unknown;
                    };
                    observations.iter().any(|observed| {
                        values.iter().any(|literal| match literal {
                            QueryLiteral::Number(value) => {
                                observed.compare(*value) == Some(Ordering::Equal)
                            }
                            QueryLiteral::Text(_) => false,
                        })
                    })
                };
                QueryMatch::from_bool(if *negated { !matched } else { matched })
            }
        }
    }
}

pub fn execute_process_query(
    query: &ProcessQuery,
    rows: &[ProcessRowSnapshot],
    max_results: usize,
) -> Result<ProcessQueryResult, ProcessQueryError> {
    query.validate()?;
    let limit = max_results.min(MAX_QUERY_RESULT_LIMIT);
    let mut matched: Vec<ProcessRowSnapshot> = rows
        .iter()
        .filter(|row| query.evaluate(row) == QueryMatch::Matched)
        .cloned()
        .collect();
    matched.sort_by(|left, right| {
        (
            left.pid,
            left.identity.map(ProcessLiveKey::start_token),
            left.name.as_str(),
        )
            .cmp(&(
                right.pid,
                right.identity.map(ProcessLiveKey::start_token),
                right.name.as_str(),
            ))
    });
    let total_matches = matched.len();
    let truncated = total_matches > limit;
    matched.truncate(limit);
    Ok(ProcessQueryResult {
        rows: matched,
        total_matches,
        truncated,
    })
}
