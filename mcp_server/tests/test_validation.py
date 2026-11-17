import pytest

from lattice_bench_mcp.validation import validate_rows


@pytest.mark.parametrize("rows", [1_000, 400_000])
def test_accepts_range_boundaries(rows):
    assert validate_rows(rows) == rows


@pytest.mark.parametrize(
    "rows",
    [999, 400_001, 0, -1, 100_000.0, "100000", True, None],
)
def test_rejects_values_that_are_not_allowed_row_counts(rows):
    with pytest.raises(ValueError, match="rows"):
        validate_rows(rows)
