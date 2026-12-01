#!/usr/bin/env python3
"""Benchmark the legacy Python phone-normalization path.

The workload replays every input in ``tests/fixtures/phone_parity.jsonl`` a
fixed number of times through ``main.normalize_phone_number``.  Run it under
``/usr/bin/time -v`` to capture wall time and peak RSS::

    /usr/bin/time -v .venv/bin/python bench/python_baseline.py \
        --legacy-dir /path/to/python/oiwa --repeat 20

Only the normalization core is measured; the bot is I/O bound on Telegram and
spends virtually all of its CPU time inside ``phonenumbers``.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import sys
import time
from pathlib import Path
from typing import Callable


def load_normalizer(legacy_dir: Path) -> Callable[[str], str | None]:
    """Import ``normalize_phone_number`` from the legacy project's ``main.py``."""
    os.environ.setdefault("BOT_TOKEN", "0:benchmark")
    spec = importlib.util.spec_from_file_location("legacy_oiwa", legacy_dir / "main.py")
    if spec is None or spec.loader is None:
        raise SystemExit(f"cannot import {legacy_dir / 'main.py'}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module.normalize_phone_number


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy-dir", type=Path, required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--repeat", type=int, default=20)
    parser.add_argument("--results", type=Path)
    args = parser.parse_args()

    normalizer = load_normalizer(args.legacy_dir)
    with args.fixture.open(encoding="utf-8") as handle:
        inputs = [json.loads(line)["input"] for line in handle]

    started = time.perf_counter()
    checksum = 0
    for _ in range(args.repeat):
        for text in inputs:
            checksum += len(normalizer(text) or "")
    elapsed_ms = (time.perf_counter() - started) * 1000.0

    if args.results is not None:
        with args.results.open("w", encoding="utf-8") as handle:
            json.dump({"checksum": checksum, "elapsed_ms": elapsed_ms}, handle)

    print(
        f"legacy python: {len(inputs)} inputs x {args.repeat} = "
        f"{len(inputs) * args.repeat} normalizations in {elapsed_ms:.1f} ms "
        f"(checksum {checksum})"
    )


if __name__ == "__main__":
    main()
