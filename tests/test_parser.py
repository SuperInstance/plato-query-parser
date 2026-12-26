"""Tests for the plato_query_parser public API.

The suite is fully deterministic: no network access, no sleeps and no
dependence on wall-clock time.
"""
import pytest

from plato_query_parser import QueryParser
from plato_query_parser.parser import ParsedQuery, QueryClause, TokenType


@pytest.fixture()
def parser():
    return QueryParser()


# --------------------------------------------------------------------------
# Empty / degenerate input
# --------------------------------------------------------------------------

def test_empty_query_returns_defaults(parser):
    pq = parser.parse("")
    assert pq == ParsedQuery()
    assert pq.clauses == []
    assert pq.keywords == []
    assert pq.tags == []
    assert pq.domains == []
    assert pq.sort_by == ""
    assert pq.sort_order == "desc"
    assert pq.limit == 20
    assert pq.page == 1


def test_whitespace_only_query_returns_defaults(parser):
    pq = parser.parse("   \t\n ")
    assert pq.clauses == []
    assert pq.keywords == []
    assert pq.limit == 20
    assert pq.page == 1


def test_raw_query_is_preserved(parser):
    pq = parser.parse("  hello world  ")
    assert pq.raw == "  hello world  "


def test_parse_is_deterministic(parser):
    first = parser.parse("domain:test #rust -bad sort:date limit:5")
    second = parser.parse("domain:test #rust -bad sort:date limit:5")
    assert first == second


def test_parser_is_reusable_between_calls(parser):
    parser.parse("domain:test")
    pq = parser.parse("room:dev")
    assert [c.field for c in pq.clauses] == ["room"]


# --------------------------------------------------------------------------
# Keywords
# --------------------------------------------------------------------------

def test_keywords_are_extracted(parser):
    pq = parser.parse("hello world")
    assert pq.keywords == ["hello", "world"]


def test_quoted_phrase_is_not_a_keyword(parser):
    pq = parser.parse('"quoted phrase"')
    assert pq.keywords == []
    assert pq.clauses == []


def test_unterminated_quote_is_tolerated(parser):
    pq = parser.parse('"unterminated quote')
    assert pq.keywords == []
    assert pq.clauses == []


def test_logic_operators_are_not_keywords(parser):
    pq = parser.parse("alpha AND beta")
    assert pq.keywords == ["alpha", "beta"]


def test_lowercase_logic_operators_are_not_keywords(parser):
    pq = parser.parse("alpha or beta")
    assert pq.keywords == ["alpha", "beta"]


def test_parentheses_do_not_produce_keywords(parser):
    pq = parser.parse("(alpha OR beta) AND gamma")
    assert pq.keywords == ["alpha", "beta", "gamma"]


def test_wildcard_is_not_a_keyword(parser):
    pq = parser.parse("wild*card")
    assert pq.keywords == ["wild", "card"]


def test_stray_punctuation_terminates_parsing(parser):
    # A lone '!' used to make the tokenizer loop forever.
    pq = parser.parse("a!b")
    assert pq.keywords == ["a", "!", "b"]
    assert pq.clauses == []


def test_lone_contains_operator_terminates_parsing(parser):
    # A lone '~' used to make the tokenizer loop forever.
    pq = parser.parse("~")
    assert pq.clauses == []


# --------------------------------------------------------------------------
# Tags
# --------------------------------------------------------------------------

def test_tag_creates_tags_clause(parser):
    pq = parser.parse("#rust")
    assert pq.tags == ["rust"]
    assert len(pq.clauses) == 1
    assert pq.clauses[0].field == "tags"
    assert pq.clauses[0].operator == "="
    assert pq.clauses[0].value == "rust"


def test_multiple_tags_are_collected(parser):
    pq = parser.parse("#rust #python")
    assert pq.tags == ["rust", "python"]
    assert [c.value for c in pq.clauses] == ["rust", "python"]


def test_tag_may_contain_dashes_and_underscores(parser):
    pq = parser.parse("#web-dev #machine_learning")
    assert pq.tags == ["web-dev", "machine_learning"]


def test_tag_alias_maps_to_tags_field(parser):
    pq = parser.parse("tag:rust")
    assert pq.tags == ["rust"]
    assert pq.clauses[0].field == "tags"


# --------------------------------------------------------------------------
# Field:value clauses and aliases
# --------------------------------------------------------------------------

def test_domain_clause_populates_domains(parser):
    pq = parser.parse("domain:test")
    assert pq.domains == ["test"]
    assert pq.clauses[0].field == "domain"
    assert pq.clauses[0].operator == "="
    assert pq.clauses[0].value == "test"


def test_from_alias_maps_to_created_after(parser):
    pq = parser.parse("from:2024")
    assert pq.clauses[0].field == "created_after"
    assert pq.clauses[0].value == "2024"


def test_before_alias_maps_to_created_before(parser):
    pq = parser.parse("before:2025")
    assert pq.clauses[0].field == "created_before"
    assert pq.clauses[0].value == "2025"


@pytest.mark.parametrize(
    "query,field,value",
    [
        ("room:dev", "room", "dev"),
        ("confidence:high", "confidence", "high"),
        ("author:me", "author", "me"),
    ],
)
def test_simple_aliases_are_applied(parser, query, field, value):
    pq = parser.parse(query)
    assert pq.clauses[0].field == field
    assert pq.clauses[0].value == value


def test_unknown_field_is_kept_verbatim(parser):
    pq = parser.parse("custom:thing")
    assert pq.clauses[0].field == "custom"
    assert pq.clauses[0].value == "thing"


def test_field_value_clause_defaults_to_equality(parser):
    pq = parser.parse("domain:test")
    clause = pq.clauses[0]
    assert clause.operator == "="
    assert clause.negated is False
    assert clause.logic == "AND"


# --------------------------------------------------------------------------
# Negation
# --------------------------------------------------------------------------

def test_negated_word_becomes_content_clause(parser):
    pq = parser.parse("-word")
    assert pq.keywords == ["word"]
    assert len(pq.clauses) == 1
    clause = pq.clauses[0]
    assert clause.field == "content"
    assert clause.operator == "!="
    assert clause.value == "word"
    assert clause.negated is True


def test_negation_before_a_hash_is_not_a_negation(parser):
    # '-' only negates when it is followed by a letter.
    pq = parser.parse("-#rust")
    assert pq.tags == []
    assert pq.clauses == []
    assert pq.keywords == ["-#rust"]


# --------------------------------------------------------------------------
# Comparison operators
# --------------------------------------------------------------------------

@pytest.mark.parametrize("operator", [">", "<", ">=", "<=", "="])
def test_comparison_operators_build_clauses(parser, operator):
    pq = parser.parse("score" + operator + "10")
    assert len(pq.clauses) == 1
    clause = pq.clauses[0]
    assert clause.field == "score"
    assert clause.operator == operator
    assert clause.value == "10"


def test_not_equal_operator_builds_clause(parser):
    pq = parser.parse("score!=5")
    clause = pq.clauses[0]
    assert clause.field == "score"
    assert clause.operator == "!="
    assert clause.value == "5"


def test_contains_operator_builds_clause(parser):
    pq = parser.parse("name~foo")
    clause = pq.clauses[0]
    assert clause.field == "name"
    assert clause.operator == "~"
    assert clause.value == "foo"


def test_comparison_without_value_is_ignored(parser):
    pq = parser.parse("score>")
    assert pq.clauses == []


def test_comparison_without_field_is_ignored(parser):
    pq = parser.parse(">10")
    assert pq.clauses == []


# --------------------------------------------------------------------------
# Meta commands
# --------------------------------------------------------------------------

def test_sort_meta_sets_sort_by(parser):
    pq = parser.parse("sort:date")
    assert pq.sort_by == "date"


def test_order_meta_sets_sort_by(parser):
    pq = parser.parse("order:date")
    assert pq.sort_by == "date"


def test_limit_meta_sets_limit(parser):
    pq = parser.parse("limit:50")
    assert pq.limit == 50


def test_page_meta_sets_page(parser):
    pq = parser.parse("page:3")
    assert pq.page == 3


def test_meta_commands_do_not_create_clauses(parser):
    pq = parser.parse("sort:date limit:10 page:2")
    assert pq.clauses == []


def test_meta_commands_can_be_combined(parser):
    pq = parser.parse("domain:test sort:date limit:10 page:2")
    assert pq.sort_by == "date"
    assert pq.limit == 10
    assert pq.page == 2
    assert [c.field for c in pq.clauses] == ["domain"]


def test_invalid_limit_keeps_default(parser):
    pq = parser.parse("limit:abc")
    assert pq.limit == 20


def test_invalid_page_keeps_default(parser):
    pq = parser.parse("page:xyz")
    assert pq.page == 1


def test_meta_command_without_value_is_ignored(parser):
    pq = parser.parse("sort:")
    assert pq.sort_by == ""


# --------------------------------------------------------------------------
# SQL-like rendering
# --------------------------------------------------------------------------

def test_to_sql_like_for_empty_query(parser):
    assert parser.to_sql_like("") == "SELECT * FROM tiles WHERE 1=1  LIMIT 20"


def test_to_sql_like_for_field_value(parser):
    assert (
        parser.to_sql_like("domain:test")
        == "SELECT * FROM tiles WHERE domain = 'test'  LIMIT 20"
    )


def test_to_sql_like_for_content_clause(parser):
    assert (
        parser.to_sql_like("-word")
        == "SELECT * FROM tiles WHERE content LIKE '%word%'  LIMIT 20"
    )


def test_to_sql_like_for_not_equal(parser):
    assert (
        parser.to_sql_like("score!=5")
        == "SELECT * FROM tiles WHERE score != '5'  LIMIT 20"
    )


def test_to_sql_like_for_contains_operator(parser):
    assert (
        parser.to_sql_like("name~foo")
        == "SELECT * FROM tiles WHERE name LIKE '%foo%'  LIMIT 20"
    )


def test_to_sql_like_joins_clauses_with_and(parser):
    assert parser.to_sql_like("#rust #python") == (
        "SELECT * FROM tiles WHERE tags = 'rust' AND tags = 'python'  LIMIT 20"
    )


def test_to_sql_like_includes_order_by_and_limit(parser):
    assert parser.to_sql_like("sort:date limit:10") == (
        "SELECT * FROM tiles WHERE 1=1 ORDER BY date DESC LIMIT 10"
    )


# --------------------------------------------------------------------------
# Statistics and tokenizer level details
# --------------------------------------------------------------------------

def test_stats_reports_operator_and_alias_counts(parser):
    assert parser.stats == {"operators": 10, "field_aliases": 7}


def test_tokenizer_recognises_token_types(parser):
    tokens = parser._tokenize('#tag "quoted" -neg ~')
    types = [t.type for t in tokens]
    assert types == [
        TokenType.TAG,
        TokenType.QUOTED,
        TokenType.NEGATION,
        TokenType.WORD,
        TokenType.COMPARISON,
    ]


def test_tokenizer_records_positions(parser):
    tokens = parser._tokenize("alpha beta")
    assert [(t.value, t.position) for t in tokens] == [("alpha", 0), ("beta", 6)]


def test_clause_dataclass_defaults():
    clause = QueryClause()
    assert clause.field == ""
    assert clause.operator == "="
    assert clause.value == ""
    assert clause.negated is False
    assert clause.logic == "AND"
