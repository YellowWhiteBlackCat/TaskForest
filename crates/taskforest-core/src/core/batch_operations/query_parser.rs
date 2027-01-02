//! Parser and validation for structured compound process queries.

use std::cmp::Ordering;

use super::query::*;
use crate::core::process::ProcessLiveKey;

fn number_le(lower: QueryNumber, upper: QueryNumber) -> bool {
    lower
        .compare(upper)
        .is_some_and(|ordering| ordering != Ordering::Greater)
}

fn validate_number(field: ProcessQueryField, value: QueryNumber) -> Result<(), ProcessQueryError> {
    let valid = match (field.kind(), value) {
        (1, QueryNumber::Integer(value)) => value >= 0,
        (2, QueryNumber::Real(real)) => real.is_finite(),
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(ProcessQueryError::InvalidValue {
            field: field.as_str().to_owned(),
            value: value.render(),
        })
    }
}

fn validate_predicate(predicate: &ProcessQueryPredicate) -> Result<(), ProcessQueryError> {
    match predicate {
        ProcessQueryPredicate::Identity { .. } => Ok(()),
        ProcessQueryPredicate::Text { field, op, value } => {
            if field.kind() != 0
                || matches!(op, QueryOp::Lt | QueryOp::Le | QueryOp::Gt | QueryOp::Ge)
            {
                return Err(ProcessQueryError::TypeMismatch {
                    field: field.as_str().to_owned(),
                });
            }
            if value.chars().count() > MAX_QUERY_VALUE_CHARS {
                return Err(ProcessQueryError::InvalidValue {
                    field: field.as_str().to_owned(),
                    value: value.clone(),
                });
            }
            if *field == ProcessQueryField::Status {
                if *op == QueryOp::Contains {
                    return Err(ProcessQueryError::InvalidOperator {
                        field: "status".to_owned(),
                        operator: "~".to_owned(),
                    });
                }
                if status_from_text(value).is_none() {
                    return Err(ProcessQueryError::InvalidStatus {
                        value: value.clone(),
                    });
                }
            }
            Ok(())
        }
        ProcessQueryPredicate::Number { field, op, value } => {
            if field.kind() == 0 || *op == QueryOp::Contains {
                return Err(ProcessQueryError::TypeMismatch {
                    field: field.as_str().to_owned(),
                });
            }
            validate_number(*field, *value)
        }
        ProcessQueryPredicate::Range {
            field,
            lower,
            upper,
        } => {
            if field.kind() == 0 {
                return Err(ProcessQueryError::TypeMismatch {
                    field: field.as_str().to_owned(),
                });
            }
            validate_number(*field, *lower)?;
            validate_number(*field, *upper)?;
            if number_le(*lower, *upper) {
                Ok(())
            } else {
                Err(ProcessQueryError::InvalidRange {
                    field: field.as_str().to_owned(),
                })
            }
        }
        ProcessQueryPredicate::Set { field, values, .. } => {
            if values.is_empty() {
                return Err(ProcessQueryError::EmptySet);
            }
            if values.len() > MAX_QUERY_SET_VALUES {
                return Err(ProcessQueryError::TooManySetValues {
                    count: values.len(),
                    maximum: MAX_QUERY_SET_VALUES,
                });
            }
            for literal in values {
                match (field.kind() == 0, literal) {
                    (true, QueryLiteral::Text(value)) => {
                        if value.chars().count() > MAX_QUERY_VALUE_CHARS {
                            return Err(ProcessQueryError::InvalidValue {
                                field: field.as_str().to_owned(),
                                value: value.clone(),
                            });
                        }
                        if *field == ProcessQueryField::Status && status_from_text(value).is_none()
                        {
                            return Err(ProcessQueryError::InvalidStatus {
                                value: value.clone(),
                            });
                        }
                    }
                    (false, QueryLiteral::Number(value)) => validate_number(*field, *value)?,
                    _ => {
                        return Err(ProcessQueryError::TypeMismatch {
                            field: field.as_str().to_owned(),
                        });
                    }
                }
            }
            Ok(())
        }
    }
}

fn validate_node(
    query: &ProcessQuery,
    depth: usize,
    terms: &mut usize,
    max_depth: &mut usize,
) -> Result<(), ProcessQueryError> {
    if depth > MAX_QUERY_NESTING {
        return Err(ProcessQueryError::NestingTooDeep {
            depth,
            maximum: MAX_QUERY_NESTING,
        });
    }
    if depth > *max_depth {
        *max_depth = depth;
    }
    match query {
        ProcessQuery::Predicate { predicate } => {
            *terms += 1;
            if *terms > MAX_QUERY_TERMS {
                return Err(ProcessQueryError::TooManyTerms {
                    count: *terms,
                    maximum: MAX_QUERY_TERMS,
                });
            }
            validate_predicate(predicate)
        }
        ProcessQuery::And { terms: nodes } | ProcessQuery::Or { terms: nodes } => {
            if nodes.len() < 2 {
                return Err(ProcessQueryError::InvalidArity { terms: nodes.len() });
            }
            for node in nodes {
                validate_node(node, depth + 1, terms, max_depth)?;
            }
            Ok(())
        }
        ProcessQuery::Not { term } => validate_node(term, depth + 1, terms, max_depth),
    }
}

impl ProcessQuery {
    pub fn parse(text: &str) -> Result<Self, ProcessQueryError> {
        if text.chars().count() > MAX_QUERY_TEXT_CHARS {
            return Err(ProcessQueryError::Syntax {
                message: "query too long".to_owned(),
            });
        }
        let mut parser = QueryParser {
            text,
            pos: 0,
            terms: 0,
        };
        let query = parser.parse_or(1)?;
        parser.skip_ws();
        if parser.pos != text.len() {
            return Err(ProcessQueryError::Syntax {
                message: "trailing input".to_owned(),
            });
        }
        query.validate()?;
        Ok(query)
    }

    pub fn validate(&self) -> Result<(usize, usize), ProcessQueryError> {
        let mut terms = 0;
        let mut depth = 0;
        validate_node(self, 1, &mut terms, &mut depth)?;
        Ok((terms, depth))
    }
}

struct QueryParser<'a> {
    text: &'a str,
    pos: usize,
    terms: usize,
}

impl<'a> QueryParser<'a> {
    fn skip_ws(&mut self) {
        while let Some(character) = self.text[self.pos..].chars().next() {
            if character.is_whitespace() {
                self.pos += character.len_utf8();
            } else {
                break;
            }
        }
    }

    fn error(&self, message: &str) -> ProcessQueryError {
        ProcessQueryError::Syntax {
            message: format!("{message} at {}", self.pos),
        }
    }

    fn eat_keyword(&mut self, keyword: &str) -> bool {
        self.skip_ws();
        let rest = &self.text[self.pos..];
        let Some(head) = rest.get(..keyword.len()) else {
            return false;
        };
        if !head.eq_ignore_ascii_case(keyword) {
            return false;
        }
        if rest[keyword.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return false;
        }
        self.pos += keyword.len();
        true
    }

    fn peek_char(&mut self) -> Option<char> {
        self.skip_ws();
        self.text[self.pos..].chars().next()
    }

    fn expect_char(&mut self, expected: char) -> Result<(), ProcessQueryError> {
        if self.peek_char() == Some(expected) {
            self.pos += expected.len_utf8();
            Ok(())
        } else {
            Err(self.error("unexpected token"))
        }
    }

    fn take_op(&mut self) -> Result<String, ProcessQueryError> {
        self.skip_ws();
        let rest = &self.text[self.pos..];
        for op in ["!=", ">=", "<=", "=", ">", "<", "~"] {
            if rest.starts_with(op) {
                self.pos += op.len();
                return Ok(op.to_owned());
            }
        }
        Err(self.error("expected operator"))
    }

    fn take_identifier(&mut self) -> Result<String, ProcessQueryError> {
        self.skip_ws();
        let rest = &self.text[self.pos..];
        let end = rest
            .char_indices()
            .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_'))
            .map_or(rest.len(), |(index, _)| index);
        if end == 0 {
            return Err(self.error("expected field"));
        }
        let word = rest[..end].to_owned();
        self.pos += end;
        Ok(word)
    }

    fn take_unquoted(&mut self) -> Result<String, ProcessQueryError> {
        self.skip_ws();
        let rest = &self.text[self.pos..];
        let end = rest
            .char_indices()
            .find(|(_, c)| c.is_whitespace() || matches!(c, ')' | ','))
            .map_or(rest.len(), |(index, _)| index);
        if end == 0 {
            return Err(self.error("expected value"));
        }
        let word = rest[..end].to_owned();
        self.pos += end;
        Ok(word)
    }

    fn take_text(&mut self) -> Result<String, ProcessQueryError> {
        self.skip_ws();
        if !self.text[self.pos..].starts_with('"') {
            let value = self.take_unquoted()?;
            if value.chars().count() > MAX_QUERY_VALUE_CHARS {
                return Err(self.error("value too long"));
            }
            return Ok(value);
        }
        self.pos += 1;
        let mut value = String::new();
        loop {
            let Some(character) = self.text[self.pos..].chars().next() else {
                return Err(self.error("unterminated string"));
            };
            self.pos += character.len_utf8();
            match character {
                '"' => break,
                '\\' => {
                    let Some(escaped) = self.text[self.pos..].chars().next() else {
                        return Err(self.error("unterminated string"));
                    };
                    self.pos += escaped.len_utf8();
                    value.push(match escaped {
                        '"' => '"',
                        '\\' => '\\',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        _ => return Err(self.error("invalid escape")),
                    });
                }
                other => value.push(other),
            }
        }
        if value.chars().count() > MAX_QUERY_VALUE_CHARS {
            return Err(self.error("value too long"));
        }
        Ok(value)
    }

    fn take_number(&mut self, field: ProcessQueryField) -> Result<QueryNumber, ProcessQueryError> {
        let raw = self.take_unquoted()?;
        let parsed = match field.kind() {
            1 => raw.parse::<i128>().ok().map(QueryNumber::Integer),
            2 => raw
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .map(QueryNumber::Real),
            _ => None,
        };
        parsed.ok_or_else(|| ProcessQueryError::InvalidValue {
            field: field.as_str().to_owned(),
            value: raw,
        })
    }

    fn count_term(&mut self) -> Result<(), ProcessQueryError> {
        self.terms += 1;
        if self.terms > MAX_QUERY_TERMS {
            Err(ProcessQueryError::TooManyTerms {
                count: self.terms,
                maximum: MAX_QUERY_TERMS,
            })
        } else {
            Ok(())
        }
    }

    fn parse_or(&mut self, depth: usize) -> Result<ProcessQuery, ProcessQueryError> {
        let first = self.parse_and(depth)?;
        let mut rest = Vec::new();
        while self.eat_keyword("or") {
            rest.push(self.parse_and(depth)?);
        }
        Ok(join_terms(first, rest, false))
    }

    fn parse_and(&mut self, depth: usize) -> Result<ProcessQuery, ProcessQueryError> {
        let first = self.parse_not(depth)?;
        let mut rest = Vec::new();
        while self.eat_keyword("and") {
            rest.push(self.parse_not(depth)?);
        }
        Ok(join_terms(first, rest, true))
    }

    fn parse_not(&mut self, depth: usize) -> Result<ProcessQuery, ProcessQueryError> {
        if !self.eat_keyword("not") {
            return self.parse_primary(depth);
        }
        let next_depth = depth + 1;
        if next_depth > MAX_QUERY_NESTING {
            return Err(ProcessQueryError::NestingTooDeep {
                depth: next_depth,
                maximum: MAX_QUERY_NESTING,
            });
        }
        Ok(ProcessQuery::Not {
            term: Box::new(self.parse_not(next_depth)?),
        })
    }

    fn parse_primary(&mut self, depth: usize) -> Result<ProcessQuery, ProcessQueryError> {
        if self.peek_char() != Some('(') {
            return self.parse_predicate();
        }
        let next_depth = depth + 1;
        if next_depth > MAX_QUERY_NESTING {
            return Err(ProcessQueryError::NestingTooDeep {
                depth: next_depth,
                maximum: MAX_QUERY_NESTING,
            });
        }
        self.pos += 1;
        let inner = self.parse_or(next_depth)?;
        self.expect_char(')')?;
        Ok(inner)
    }

    fn parse_set(
        &mut self,
        field: ProcessQueryField,
        negated: bool,
    ) -> Result<ProcessQuery, ProcessQueryError> {
        self.expect_char('(')?;
        if self.peek_char() == Some(')') {
            return Err(ProcessQueryError::EmptySet);
        }
        let mut values = Vec::new();
        loop {
            if values.len() >= MAX_QUERY_SET_VALUES {
                return Err(ProcessQueryError::TooManySetValues {
                    count: values.len() + 1,
                    maximum: MAX_QUERY_SET_VALUES,
                });
            }
            let literal = if field.kind() == 0 {
                QueryLiteral::Text(self.take_text()?)
            } else {
                QueryLiteral::Number(self.take_number(field)?)
            };
            values.push(literal);
            match self.peek_char() {
                Some(',') => self.pos += 1,
                Some(')') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(self.error("expected , or )")),
            }
        }
        self.count_term()?;
        Ok(ProcessQuery::Predicate {
            predicate: ProcessQueryPredicate::Set {
                field,
                negated,
                values,
            },
        })
    }

    fn parse_predicate(&mut self) -> Result<ProcessQuery, ProcessQueryError> {
        self.count_term()?;
        let field_word = self.take_identifier()?;
        if field_word.eq_ignore_ascii_case("identity") {
            let op = self.take_op()?;
            if op != "=" {
                return Err(ProcessQueryError::InvalidOperator {
                    field: "identity".to_owned(),
                    operator: op,
                });
            }
            let raw = self.take_unquoted()?;
            let key = parse_identity(&raw).ok_or_else(|| ProcessQueryError::InvalidValue {
                field: "identity".to_owned(),
                value: raw,
            })?;
            return Ok(ProcessQuery::Predicate {
                predicate: ProcessQueryPredicate::Identity { key },
            });
        }
        let field = ProcessQueryField::parse(&field_word)
            .ok_or(ProcessQueryError::UnknownField { field: field_word })?;
        if self.eat_keyword("in") {
            return self.parse_set(field, false);
        }
        if self.eat_keyword("not") {
            if !self.eat_keyword("in") {
                return Err(self.error("expected in"));
            }
            return self.parse_set(field, true);
        }
        if self.eat_keyword("between") {
            if field.kind() == 0 {
                return Err(ProcessQueryError::TypeMismatch {
                    field: field.as_str().to_owned(),
                });
            }
            let lower = self.take_number(field)?;
            if !self.eat_keyword("and") {
                return Err(self.error("expected and"));
            }
            let upper = self.take_number(field)?;
            return Ok(ProcessQuery::Predicate {
                predicate: ProcessQueryPredicate::Range {
                    field,
                    lower,
                    upper,
                },
            });
        }
        let op_text = self.take_op()?;
        if field.kind() == 0 {
            let op = match op_text.as_str() {
                "=" => QueryOp::Eq,
                "!=" => QueryOp::Ne,
                "~" => QueryOp::Contains,
                _ => {
                    return Err(ProcessQueryError::InvalidOperator {
                        field: field.as_str().to_owned(),
                        operator: op_text,
                    });
                }
            };
            let value = self.take_text()?;
            Ok(ProcessQuery::Predicate {
                predicate: ProcessQueryPredicate::Text { field, op, value },
            })
        } else {
            let op = match op_text.as_str() {
                "=" => QueryOp::Eq,
                "!=" => QueryOp::Ne,
                "<" => QueryOp::Lt,
                "<=" => QueryOp::Le,
                ">" => QueryOp::Gt,
                ">=" => QueryOp::Ge,
                _ => {
                    return Err(ProcessQueryError::InvalidOperator {
                        field: field.as_str().to_owned(),
                        operator: op_text,
                    });
                }
            };
            let value = self.take_number(field)?;
            Ok(ProcessQuery::Predicate {
                predicate: ProcessQueryPredicate::Number { field, op, value },
            })
        }
    }
}

fn join_terms(first: ProcessQuery, rest: Vec<ProcessQuery>, and: bool) -> ProcessQuery {
    if rest.is_empty() {
        return first;
    }
    let mut terms = Vec::with_capacity(rest.len() + 1);
    terms.push(first);
    terms.extend(rest);
    if and {
        ProcessQuery::And { terms }
    } else {
        ProcessQuery::Or { terms }
    }
}

fn parse_identity(raw: &str) -> Option<ProcessLiveKey> {
    let (pid_text, token_text) = raw.split_once(':')?;
    ProcessLiveKey::new(pid_text.parse().ok()?, token_text.parse().ok()?)
}
