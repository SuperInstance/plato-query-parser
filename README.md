# plato-query-parser

Turns a search string into structured clauses, tags and keywords, and can print them as a SQL `SELECT`.

```rust
use plato_query_parser::QueryParser;

let parser = QueryParser::new();
let query = "domain:rust #async -draft limit:5";
assert_eq!(parser.parse(query).tags, vec!["async"]);
assert_eq!(
    parser.to_sql_like(query).unwrap(),
    "SELECT * FROM tiles WHERE domain = 'rust' AND tags = 'async' \
     AND NOT (content LIKE '%draft%' ESCAPE '\\') LIMIT 5"
);
```

Syntax: `word`, `"quoted text"`, `#tag`, `field:value`, `field>=value` (also `=`, `!=`, `<`, `>`, `<=`, `~`), `AND`, `OR`, `NOT` or `-`, `sort:field`, `order:asc`, `limit:n`, `page:n`. Parentheses and wildcards are not supported and are reported as errors.

## Install

```toml
[dependencies]
plato_query_parser = "0.2"
```

A Python package with the same name lives in this repository (`pip install plato-query-parser`). The notes above describe the Rust crate.

MIT licence.
