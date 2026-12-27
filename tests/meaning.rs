//! What a query means must survive parsing and SQL printing.
use plato_query_parser::QueryParser;

fn sql(q: &str) -> String {
    QueryParser::new().to_sql_like(q).unwrap()
}

fn refused(q: &str) -> bool {
    QueryParser::new().to_sql_like(q).is_err()
}

#[test]
fn values_are_quoted() {
    assert!(sql(r#"author:"O'Brien""#).contains("author = 'O''Brien'"));
    assert!(sql("title~50%_x").contains(r"title LIKE '%50\%\_x%' ESCAPE '\'"));
}

#[test]
fn or_not_and_bare_words_are_kept() {
    assert!(sql("a:1 OR b:2").contains("a = '1' OR b = '2'"));
    assert!(sql("NOT #x").contains("tags != 'x'"));
    assert!(sql("-draft").contains(r"NOT (content LIKE '%draft%' ESCAPE '\')"));
    assert!(sql("hello").contains("content LIKE '%hello%'"));
    assert!(sql(r#""two words""#).contains("content LIKE '%two words%'"));
}

#[test]
fn values_may_contain_punctuation_and_comparisons_work() {
    assert!(sql("url:http://a.b/?x=1").contains("url = 'http://a.b/?x=1'"));
    assert!(sql("confidence>=0.5 -author!=bo").contains("confidence >= '0.5' AND author = 'bo'"));
    assert_eq!(
        sql("limit:5 page:3 sort:date order:asc"),
        "SELECT * FROM tiles WHERE 1=1 ORDER BY date ASC LIMIT 5 OFFSET 10"
    );
}

#[test]
fn what_cannot_be_expressed_is_refused() {
    for q in [
        "(a:1 OR b:2) c:3",
        "name:foo*",
        "a:",
        "OR a",
        "a OR",
        "NOT",
        ":x",
        "!",
        "> 3",
        "limit:abc",
        "limit:-1",
        "page:0",
        "sort:a;drop",
        "a'b:1",
        r#""unterminated"#,
    ] {
        assert!(refused(q), "{q}");
    }
}

#[test]
fn any_input_returns() {
    let parser = QueryParser::new();
    let chars: Vec<char> = "ab :~!<>=\"'()*#-é%_\\\0".chars().collect();
    let mut x = 7u64;
    for _ in 0..20000 {
        let q: String = (0..x % 12)
            .map(|i| chars[((x >> (i * 3)) % chars.len() as u64) as usize])
            .collect();
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
        parser.parse(&q);
        let _ = parser.to_sql_like(&q);
    }
    parser.parse(&"word ".repeat(100_000));
}

#[test]
fn unknown_comparisons_are_errors() {
    let p = QueryParser::default();
    for q in ["a!b", "a~=b", "a!~b", "a==b", "a<>b", "a>=<5"] {
        assert!(p.to_sql_like(q).is_err(), "{q}");
    }
    for q in ["a=b", "a!=b", "a<=b", "a>=b", "a~b", "a=\"=b\"", "a:~b"] {
        assert!(p.to_sql_like(q).is_ok(), "{q}");
    }
}

#[test]
fn excluded_terms_are_not_listed_as_wanted() {
    let p = QueryParser::new();
    for q in [
        "-#draft",
        "NOT tag:draft",
        "tag!=draft",
        "domain!=rust",
        "-domain:rust",
        "domain>3",
    ] {
        let pq = p.parse(q);
        assert!(pq.tags.is_empty() && pq.domains.is_empty(), "{q}: {pq:?}");
    }
    let pq = p.parse("#a domain:b NOT domain!=c");
    assert_eq!(
        (pq.tags, pq.domains),
        (
            vec!["a".to_string()],
            vec!["b".to_string(), "c".to_string()]
        )
    );
}
