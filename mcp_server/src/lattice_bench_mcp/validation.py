MIN_ROWS = 1_000
MAX_ROWS = 400_000


def validate_rows(rows: object) -> int:
    if type(rows) is not int:
        raise ValueError(f"rows must be an integer, got {type(rows).__name__}")
    if not MIN_ROWS <= rows <= MAX_ROWS:
        raise ValueError(
            f"rows must be between {MIN_ROWS:,} and {MAX_ROWS:,}, got {rows:,}"
        )
    return rows
