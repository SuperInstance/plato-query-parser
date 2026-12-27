#![doc = include_str!("../README.md")]

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum TokenType {
    Word,
    Quoted,
    Operator,
    Comparison,
    Logic,
    Wildcard,
    Negation,
    Tag,
    ParenOpen,
    ParenClose,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub token_type: TokenType,
    pub value: String,
    pub position: usize,
}

#[derive(Debug, Clone)]
pub struct QueryClause {
    pub field: String,
    pub operator: String,
    pub value: String,
    pub negated: bool,
    pub logic: String,
}

impl Default for QueryClause {
    fn default() -> Self {
        QueryClause {
            field: String::new(),
            operator: "=".to_string(),
            value: String::new(),
            negated: false,
            logic: "AND".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParsedQuery {
    pub clauses: Vec<QueryClause>,
    pub raw: String,
    pub keywords: Vec<String>,
    pub tags: Vec<String>,
    pub domains: Vec<String>,
    pub sort_by: String,
    pub sort_order: String,
    pub limit: i32,
    pub page: i32,
    /// Parts of the query that could not be understood. When this is not empty,
    /// the other fields are incomplete and `to_sql_like` refuses.
    pub errors: Vec<String>,
}

impl Default for ParsedQuery {
    fn default() -> Self {
        ParsedQuery {
            clauses: Vec::new(),
            raw: String::new(),
            keywords: Vec::new(),
            tags: Vec::new(),
            domains: Vec::new(),
            sort_by: String::new(),
            sort_order: "desc".to_string(),
            limit: 20,
            page: 1,
            errors: Vec::new(),
        }
    }
}

pub struct QueryParser {
    operators: Vec<String>,
    field_aliases: HashMap<String, String>,
}

impl Default for QueryParser {
    fn default() -> Self {
        Self::new()
    }
}

impl QueryParser {
    pub fn new() -> Self {
        let field_aliases = [
            ("domain", "domain"),
            ("tag", "tags"),
            ("room", "room"),
            ("from", "created_after"),
            ("before", "created_before"),
            ("confidence", "confidence"),
            ("author", "author"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let operators = [
            "=", "!=", ">", "<", ">=", "<=", "~", "contains", "starts", "ends",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        QueryParser {
            operators,
            field_aliases,
        }
    }

    /// Parses a query. Every search term becomes a clause (bare words and quoted
    /// text search `content`); `AND` is implied, `OR` binds more loosely than
    /// `AND`, `NOT` or a leading `-` negates the next term. What cannot be
    /// understood is listed in `errors`.
    pub fn parse(&self, query: &str) -> ParsedQuery {
        let mut pq = ParsedQuery {
            raw: query.to_string(),
            ..ParsedQuery::default()
        };
        let tokens = self.tokenize(query, &mut pq.errors);
        let mut tokens = tokens.into_iter().peekable();
        let mut negated = false;
        let mut logic: Option<&str> = None;
        while let Some(t) = tokens.next() {
            let (field, operator, value) = match t.token_type {
                TokenType::Negation => {
                    negated = !negated;
                    continue;
                }
                TokenType::Logic => {
                    if logic.is_some() || negated || pq.clauses.is_empty() {
                        pq.errors.push(format!("misplaced {}", t.value));
                    }
                    logic = Some(if t.value == "OR" { "OR" } else { "AND" });
                    continue;
                }
                TokenType::Tag => ("tags".to_string(), "=".to_string(), t.value),
                TokenType::Word | TokenType::Quoted => {
                    ("content".to_string(), "~".to_string(), t.value)
                }
                TokenType::Operator | TokenType::Comparison => {
                    // Only valid after a field name, handled below.
                    pq.errors
                        .push(format!("unexpected {:?} at {}", t.value, t.position));
                    continue;
                }
                TokenType::Wildcard | TokenType::ParenOpen | TokenType::ParenClose => {
                    pq.errors.push(format!("{:?} is not supported", t.value));
                    continue;
                }
            };
            // A word followed by ':' or a comparison is a field name.
            let infix = tokens.next_if(|n| {
                t.token_type == TokenType::Word
                    && matches!(n.token_type, TokenType::Operator | TokenType::Comparison)
            });
            let (field, operator, value) = match infix {
                None => (field, operator, value),
                Some(op) => {
                    let Some(v) = tokens
                        .next_if(|n| matches!(n.token_type, TokenType::Word | TokenType::Quoted))
                    else {
                        pq.errors.push(format!("{value:?} has no value"));
                        negated = false;
                        logic = None;
                        continue;
                    };
                    let comparison = op.token_type == TokenType::Comparison;
                    if comparison
                        && (!["=", "!=", ">", "<", ">=", "<=", "~"].contains(&op.value.as_str())
                            || (v.token_type == TokenType::Word
                                && v.value.starts_with(['=', '!', '<', '>', '~'])))
                    {
                        pq.errors
                            .push(format!("unknown comparison after {value:?}"));
                        negated = false;
                        logic = None;
                        continue;
                    }
                    if !is_identifier(&value) {
                        pq.errors.push(format!("{value:?} is not a field name"));
                        continue;
                    }
                    let operator = if op.token_type == TokenType::Operator {
                        "="
                    } else {
                        &op.value
                    };
                    if operator == "="
                        && op.token_type == TokenType::Operator
                        && ["sort", "order", "limit", "page"].contains(&value.as_str())
                    {
                        if negated || logic == Some("OR") {
                            pq.errors
                                .push(format!("{value} cannot be negated or OR-ed"));
                        }
                        negated = false;
                        self.meta(&mut pq, &value, &v.value);
                        continue;
                    }
                    let field = self.field_aliases.get(&value).unwrap_or(&value);
                    (field.clone(), operator.to_string(), v.value)
                }
            };
            let operator = match (negated, operator.as_str()) {
                (true, "=") => "!=".to_string(),
                (true, "!=") => "=".to_string(),
                _ => operator,
            };
            // `negated` on an "=" that came from a negated "!=" is not set: they cancel.
            let clause_negated = negated && operator != "=";
            if field == "content" && operator == "~" && !negated {
                pq.keywords.push(value.clone());
            }
            // Only terms that are asked for are listed, not excluded or ranged ones.
            let wanted = !clause_negated && (operator == "=" || operator == "~");
            if field == "tags" && wanted {
                pq.tags.push(value.clone());
            }
            if field == "domain" && wanted {
                pq.domains.push(value.clone());
            }
            pq.clauses.push(QueryClause {
                field,
                operator,
                value,
                negated: clause_negated,
                logic: logic.take().unwrap_or("AND").to_string(),
            });
            negated = false;
        }
        if negated || logic.is_some() {
            pq.errors.push("query ends with NOT, AND or OR".to_string());
        }
        pq
    }

    fn meta(&self, pq: &mut ParsedQuery, name: &str, value: &str) {
        let lower = value.to_ascii_lowercase();
        let number = value.parse::<i32>().ok().filter(|n| *n >= 1);
        match name {
            "order" if lower == "asc" || lower == "desc" => pq.sort_order = lower,
            "sort" | "order" if is_identifier(value) => pq.sort_by = value.to_string(),
            "limit" if number.is_some() => pq.limit = number.unwrap_or(pq.limit),
            "page" if number.is_some() => pq.page = number.unwrap_or(pq.page),
            _ => pq.errors.push(format!("bad {name} value {value:?}")),
        }
    }

    fn tokenize(&self, query: &str, errors: &mut Vec<String>) -> Vec<Token> {
        let chars: Vec<char> = query.chars().collect();
        let mut tokens: Vec<Token> = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c.is_whitespace() {
                i += 1;
                continue;
            }
            let start = i;
            // Right after ':' or a comparison everything up to a space is the value.
            let is_value = matches!(
                tokens.last().map(|t| &t.token_type),
                Some(TokenType::Operator | TokenType::Comparison)
            );
            let next = chars.get(i + 1).copied();
            let (token_type, value) = if c == '"' {
                let mut j = i + 1;
                while j < chars.len() && chars[j] != '"' {
                    j += 1;
                }
                if j == chars.len() {
                    errors.push("unterminated quote".to_string());
                }
                let value = chars[i + 1..j].iter().collect();
                i = j + 1;
                (TokenType::Quoted, value)
            } else if c == '(' || c == ')' {
                i += 1;
                let kind = if c == '(' {
                    TokenType::ParenOpen
                } else {
                    TokenType::ParenClose
                };
                (kind, c.to_string())
            } else if !is_value && c == '#' {
                i += 1;
                while i < chars.len() && (chars[i].is_alphanumeric() || "-_".contains(chars[i])) {
                    i += 1;
                }
                if i == start + 1 {
                    errors.push("'#' without a tag name".to_string());
                    continue;
                }
                (TokenType::Tag, chars[start + 1..i].iter().collect())
            } else if !is_value && c == '-' && next.is_some_and(|n| !n.is_whitespace()) {
                i += 1;
                (TokenType::Negation, "-".to_string())
            } else if "><!~=".contains(c) && !is_value {
                i += if c != '=' && next == Some('=') { 2 } else { 1 };
                (TokenType::Comparison, chars[start..i].iter().collect())
            } else if c == ':' && !is_value {
                i += 1;
                (TokenType::Operator, ":".to_string())
            } else {
                while i < chars.len()
                    && !chars[i].is_whitespace()
                    && !"()\"".contains(chars[i])
                    && (is_value || !":*!~<>=".contains(chars[i]))
                {
                    i += 1;
                }
                if i == start {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                let lower = word.to_ascii_lowercase();
                if is_value {
                    if word.contains('*') {
                        errors.push("wildcards are not supported".to_string());
                    }
                    (TokenType::Word, word)
                } else if word == "*" {
                    (TokenType::Wildcard, word)
                } else if lower == "not" {
                    (TokenType::Negation, "-".to_string())
                } else if lower == "and" || lower == "or" {
                    (TokenType::Logic, lower.to_ascii_uppercase())
                } else {
                    (TokenType::Word, word)
                }
            };
            tokens.push(Token {
                token_type,
                value,
                position: start,
            });
        }
        tokens
    }

    /// Writes the query as a `SELECT` over a `tiles` table. Values are quoted and
    /// `LIKE` patterns escaped; field names must be plain identifiers but are not
    /// checked against a schema. Prefer your database's bound parameters where you
    /// can. Fails if the query has any `errors`.
    pub fn to_sql_like(&self, query: &str) -> Result<String, String> {
        let pq = self.parse(query);
        if !pq.errors.is_empty() {
            return Err(pq.errors.join("; "));
        }
        if query.contains('\0') {
            return Err("query contains NUL".to_string());
        }
        let mut condition = String::new();
        for c in &pq.clauses {
            let plain = c.value.replace('\'', "''");
            let like = plain
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let mut part = match c.operator.as_str() {
                "~" => format!("{} LIKE '%{like}%' ESCAPE '\\'", c.field),
                op => format!("{} {op} '{plain}'", c.field),
            };
            if c.negated && c.operator != "!=" {
                part = format!("NOT ({part})");
            }
            if !condition.is_empty() {
                condition.push_str(&format!(" {} ", c.logic));
            }
            condition.push_str(&part);
        }
        if condition.is_empty() {
            condition.push_str("1=1");
        }
        let mut sql = format!("SELECT * FROM tiles WHERE {condition}");
        if !pq.sort_by.is_empty() {
            let order = pq.sort_order.to_uppercase();
            sql.push_str(&format!(" ORDER BY {} {order}", pq.sort_by));
        }
        sql.push_str(&format!(" LIMIT {}", pq.limit));
        if pq.page > 1 {
            let offset = i64::from(pq.page - 1) * i64::from(pq.limit);
            sql.push_str(&format!(" OFFSET {offset}"));
        }
        Ok(sql)
    }

    pub fn stats(&self) -> HashMap<String, usize> {
        let mut map = HashMap::new();
        map.insert("operators".to_string(), self.operators.len());
        map.insert("field_aliases".to_string(), self.field_aliases.len());
        map
    }
}

fn is_identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_parse() {
        let parser = QueryParser::new();
        let pq = parser.parse("hello world");
        assert_eq!(pq.keywords, vec!["hello", "world"]);
    }

    #[test]
    fn test_tag_parse() {
        let parser = QueryParser::new();
        let pq = parser.parse("#rust");
        assert_eq!(pq.tags, vec!["rust"]);
    }

    #[test]
    fn test_sql_like() {
        let parser = QueryParser::new();
        let sql = parser.to_sql_like("domain:test");
        assert!(sql.unwrap().contains("domain = 'test'"));
    }

    #[test]
    fn test_meta_commands_are_applied() {
        let parser = QueryParser::new();
        let pq = parser.parse("sort:date limit:50 page:3");
        assert_eq!(pq.sort_by, "date");
        assert_eq!(pq.limit, 50);
        assert_eq!(pq.page, 3);
        assert!(pq.clauses.is_empty() && pq.errors.is_empty());
    }

    #[test]
    fn test_meta_command_with_invalid_limit_keeps_default() {
        let parser = QueryParser::new();
        let pq = parser.parse("limit:abc");
        assert_eq!(pq.limit, 20);
    }

    #[test]
    fn test_contains_operator_builds_clause() {
        let parser = QueryParser::new();
        let pq = parser.parse("name~foo");
        assert_eq!(pq.clauses.len(), 1);
        assert_eq!(pq.clauses[0].field, "name");
        assert_eq!(pq.clauses[0].operator, "~");
        assert_eq!(pq.clauses[0].value, "foo");
    }
}
