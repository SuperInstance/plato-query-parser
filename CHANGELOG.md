# Changelog (Rust crate)

## 0.2.0

Breaking:

- Every term is now a clause, including bare words and quoted text (field `content`).
- `ParsedQuery` has an `errors` list; `to_sql_like` returns `Result<String, String>` and refuses a query that has errors, including parentheses and wildcards.
- `keywords` lists only bare words and quoted text that are not negated.

Fixed:

- `tags` and `domains` no longer list excluded terms (`-#draft`, `domain!=rust`).
- Some punctuation made parsing loop until memory ran out.
- `OR`, `NOT`, negated words, comparisons and `page:` were dropped or misread in the SQL.
- Stricter quoting and field names in the SQL output.
- Comparisons other than the listed ones, such as `<>`, `==` or `!`, are errors.
- Long queries took quadratic time.
