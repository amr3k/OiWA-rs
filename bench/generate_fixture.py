#!/usr/bin/env python3
"""Generate the deterministic A/B parity fixture from the legacy Python bot.

The fixture is a JSON Lines file where every line has the shape::

    {"seed": <int>, "input": "<raw text>", "expected": "<digits>" | null}

``expected`` is the value returned by ``main.normalize_phone_number`` from the
legacy Python project (``null`` when the legacy function rejects the input).

Seeds ``1..N`` contribute reproducible fuzz cases; seed ``0`` holds the curated
and metadata-derived cases.  Regenerating the fixture with the same arguments
always produces the same bytes.

Usage::

    python3 bench/generate_fixture.py \
        --legacy-dir /path/to/python/oiwa \
        --out tests/fixtures/phone_parity.jsonl
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import random
import sys
from pathlib import Path
from typing import Callable

SEPARATORS = (" ", "-", ".", "/", "(", ")")
FUZZ_ALPHABET = "0123456789 +-()./"
MAX_SEED = 100
FUZZ_CASES_PER_SEED = 20


def load_normalizer(legacy_dir: Path) -> Callable[[str], str | None]:
    """Import ``normalize_phone_number`` from the legacy project's ``main.py``."""
    os.environ.setdefault("BOT_TOKEN", "0:fixture-generator")
    spec = importlib.util.spec_from_file_location("legacy_oiwa", legacy_dir / "main.py")
    if spec is None or spec.loader is None:
        raise SystemExit(f"cannot import {legacy_dir / 'main.py'}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module.normalize_phone_number


def spaced(number: str, width: int) -> str:
    """Insert a space every ``width`` digits of ``number``."""
    out: list[str] = []
    for index, char in enumerate(number):
        if index and index % width == 0 and char.isdigit():
            out.append(" ")
        out.append(char)
    return "".join(out)


def metadata_cases() -> list[str]:
    """Build real, valid international numbers from every supported region."""
    from phonenumbers import SUPPORTED_REGIONS, format_number, PhoneNumberFormat
    from phonenumbers import PhoneNumberType, example_number_for_type

    cases: list[str] = []
    kinds = (
        PhoneNumberType.FIXED_LINE,
        PhoneNumberType.MOBILE,
        PhoneNumberType.TOLL_FREE,
        PhoneNumberType.VOIP,
    )
    for region in sorted(SUPPORTED_REGIONS):
        seen: set[str] = set()
        for kind in kinds:
            number = example_number_for_type(region, kind)
            if number is None:
                continue
            e164 = format_number(number, PhoneNumberFormat.E164)
            if e164 in seen:
                continue
            seen.add(e164)
            digits = e164[1:]
            cases.extend(
                [
                    e164,
                    "00" + digits,
                    spaced(e164, 3),
                    " " + e164 + " ",
                    e164.replace("+", "+ "),
                    spaced(e164, 4).replace(" ", "-"),
                    "(" + e164 + ")",
                ]
            )
    return cases


def curated_cases() -> list[str]:
    """Hand-picked edge cases that exercise the normalization pipeline."""
    return [
        "",
        " ",
        "\t",
        "+",
        "++",
        "00",
        "000",
        "0",
        "12345",
        "abc",
        "/start",
        "whatsapp",
        "+0",
        "+00",
        "+1",
        "+1234",
        "+999999999999",
        "++123",
        "+abc123",
        "+44 abc 123",
        "+44 7419 651046",
        "0044 7419 651046",
        "  +44 7419 651046  ",
        "+44-7419-651046",
        "+44 (7419) 651046",
        "+44.7419.651046",
        "+44/7419/651046",
        "+44\t7419\n651046",
        "+447419651046x123",
        "+447419651046 ext. 123",
        "+1 800 FLOWERS",
        "+1-800-356-9377",
        "+1 (202) 555-0143",
        "+20 100 123 4567",
        "0020 100 123 4567",
        "+201001234567",
        "+971501234567",
        "+966 11 123 4567",
        "+81 90 1234 5678",
        "+86 138 0013 8000",
        "+61 412 345 678",
        "+55 11 91234 5678",
        "+7 495 123 45 67",
        "+380 44 123 4567",
        "+998 71 123 45 67",
        "+999 999 999 999",
        "+１２３４５６７８９",
        "＋４４７４１９６５１０４６",
        "\u00a0+447419651046\u00a0",
        "\u2003+447419651046",
        "+44\u200b7419651046",
    ]


def fuzz_cases(seed: int) -> list[str]:
    """Deterministically fuzz the phone normalization pipeline."""
    rng = random.Random(seed)
    cases: list[str] = []
    for _ in range(FUZZ_CASES_PER_SEED):
        length = rng.randint(0, 24)
        prefix = ""
        roll = rng.random()
        if roll < 0.30:
            prefix = "+"
        elif roll < 0.45:
            prefix = "00"
        body = "".join(rng.choice(FUZZ_ALPHABET) for _ in range(length))
        cases.append(prefix + body)
    return cases


def build_fixture(normalizer: Callable[[str], str | None]) -> list[dict[str, object]]:
    """Return every fixture record, ordered deterministically."""
    rows: list[dict[str, object]] = []

    def add(seed: int, text: str) -> None:
        rows.append({"seed": seed, "input": text, "expected": normalizer(text)})

    for text in curated_cases() + metadata_cases():
        add(0, text)

    for seed in range(1, MAX_SEED + 1):
        for text in fuzz_cases(seed):
            add(seed, text)

    return rows


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    normalizer = load_normalizer(args.legacy_dir)
    rows = build_fixture(normalizer)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", encoding="utf-8", newline="\n") as handle:
        for row in rows:
            handle.write(json.dumps(row, ensure_ascii=False, sort_keys=True))
            handle.write("\n")

    valid = sum(1 for row in rows if row["expected"] is not None)
    print(
        f"wrote {len(rows)} cases ({valid} valid, {len(rows) - valid} rejected) "
        f"to {args.out}"
    )


if __name__ == "__main__":
    main()
