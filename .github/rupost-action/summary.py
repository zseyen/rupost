#!/usr/bin/env python3
"""Render a GitHub Step Summary from a RuPost JSON report."""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path


def load_reports(path: Path) -> list[dict]:
    if not path.is_file() or path.stat().st_size == 0:
        return []
    data = json.loads(path.read_text(encoding="utf-8"))
    if isinstance(data, list):
        return data
    raise SystemExit(f"unexpected JSON report shape in {path}")


def main() -> int:
    report_file = Path(sys.argv[1])
    exit_code = int(sys.argv[2])
    incident_dir = sys.argv[3] if len(sys.argv) > 3 else ""
    summary_path = os.environ.get("GITHUB_STEP_SUMMARY")

    try:
        reports = load_reports(report_file)
    except (OSError, json.JSONDecodeError, SystemExit):
        reports = []
    total = passed = failed = skipped = 0
    failures: list[str] = []
    for report in reports:
        file_path = report.get("file_path", "?")
        for item in report.get("results", []):
            total += 1
            if item.get("skipped"):
                skipped += 1
                continue
            if item.get("success"):
                passed += 1
                continue
            failed += 1
            name = item.get("name") or f"#{item.get('request_number', '?')}"
            failures.append(
                f"- `{file_path}` {name}: {item.get('method', '')} {item.get('url', '')}"
            )
            err = item.get("error")
            if isinstance(err, str) and err.strip():
                failures.append(f"  - error: {err.strip()}")
            for assertion in item.get("assertions", []):
                if not assertion.get("passed", True):
                    raw = assertion.get("raw", "")
                    message = assertion.get("message") or ""
                    failures.append(f"  - `{raw}` {message}".rstrip())

    if exit_code == 0:
        verdict = "passed"
        meaning = "all selected requests succeeded"
    elif exit_code == 1:
        verdict = "failed"
        meaning = "assertion or request failure (exit 1)"
    elif exit_code == 2:
        verdict = "error"
        meaning = "configuration, parse, or artifact error (exit 2)"
    elif exit_code in (130, 143):
        verdict = "interrupted"
        meaning = f"process interrupted (exit {exit_code})"
    else:
        verdict = "failed"
        meaning = f"unexpected exit {exit_code}"

    lines = [
        "## RuPost",
        "",
        f"- Result: **{verdict}** — {meaning}",
        f"- Requests: {passed} passed, {failed} failed, {skipped} skipped, {total} total",
        f"- JSON report: `{report_file}`",
    ]
    if failures:
        lines.extend(["", "### Failures", *failures[:40]])
        if len(failures) > 40:
            lines.append(f"- … {len(failures) - 40} more lines omitted")
    if incident_dir:
        lines.extend(
            [
                "",
                "### Incident bundle",
                f"- Directory: `{incident_dir}`",
                f"- Replay: `rupost t {incident_dir}/repro.http --strict-vars`",
            ]
        )

    text = "\n".join(lines) + "\n"
    sys.stdout.write(text)
    if summary_path:
        with open(summary_path, "a", encoding="utf-8") as fh:
            fh.write(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
