import json
import os
import re
import uuid
from datetime import datetime, timezone
from pathlib import Path

from .config import MEASUREMENTS_DIR

_RUN_ID = re.compile(r"^[A-Za-z0-9_-]+$")


def new_run_identity(tool: str) -> tuple[str, str]:
    now = datetime.now(timezone.utc)
    run_id = f"{tool}-{now.strftime('%Y%m%dT%H%M%SZ')}-{uuid.uuid4().hex}"
    timestamp = now.isoformat(timespec="milliseconds").replace("+00:00", "Z")
    return run_id, timestamp


def save_measurement(record: dict) -> Path:
    run_id = record.get("run_id")
    if not isinstance(run_id, str) or not _RUN_ID.fullmatch(run_id):
        raise ValueError("measurement record has no valid run_id")

    directory = MEASUREMENTS_DIR
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{run_id}.json"
    if path.exists():
        raise FileExistsError(f"measurement already exists: {path}")

    tmp = path.with_name(f".{path.name}.tmp")
    payload = json.dumps(record, indent=2, sort_keys=True) + "\n"
    try:
        tmp.write_text(payload, encoding="utf-8")
        os.replace(tmp, path)
    finally:
        tmp.unlink(missing_ok=True)
    return path
