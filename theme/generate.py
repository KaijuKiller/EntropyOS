#!/usr/bin/env python3
"""Render every theme template from palette.toml.

Usage:
    python3 theme/generate.py            # writes theme/generated/
    python3 theme/generate.py --check    # exit 1 if generated/ is out of date (for CI)

Template syntax (files under theme/templates/, ending in .tmpl):
    {{ red.primary }}            -> #d41f2f
    {{ red.primary | nohash }}   -> d41f2f
    {{ red.primary | rgb }}      -> 212, 31, 47
    {{ red.primary | rgbf }}     -> 0.831, 0.122, 0.184
    {{ red.primary | argb }}     -> #ffd41f2f   (Qt color scheme format)
    {{ red.primary | r }}        -> 212         (also g, b: one decimal channel)
    {{ ui.gaps }}                -> 6           (non-color values print as-is)

The output path mirrors the template path, minus ".tmpl".
"""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from pathlib import Path

THEME_DIR = Path(__file__).resolve().parent
PALETTE = THEME_DIR / "palette.toml"
TEMPLATES = THEME_DIR / "templates"
OUTPUT = THEME_DIR / "generated"

HEX_RE = re.compile(r"^#[0-9a-fA-F]{6}$")
TOKEN_RE = re.compile(r"\{\{\s*([a-z0-9_.]+)\s*(?:\|\s*([a-z]+)\s*)?\}\}")


def _rgb(value: str) -> tuple[int, int, int]:
    return int(value[1:3], 16), int(value[3:5], 16), int(value[5:7], 16)


FILTERS = {
    "nohash": lambda v: v[1:],
    "rgb": lambda v: ", ".join(str(c) for c in _rgb(v)),
    "rgbf": lambda v: ", ".join(f"{c / 255:.3f}" for c in _rgb(v)),
    "argb": lambda v: "#ff" + v[1:].lower(),
    "r": lambda v: str(_rgb(v)[0]),
    "g": lambda v: str(_rgb(v)[1]),
    "b": lambda v: str(_rgb(v)[2]),
}


def flatten(table: dict, prefix: str = "") -> dict[str, object]:
    flat: dict[str, object] = {}
    for key, value in table.items():
        path = f"{prefix}{key}"
        if isinstance(value, dict):
            flat.update(flatten(value, path + "."))
        else:
            flat[path] = value
    return flat


def validate(values: dict[str, object]) -> None:
    for key, value in values.items():
        if isinstance(value, str) and value.startswith("#") and not HEX_RE.match(value):
            sys.exit(f"palette.toml: {key} = {value!r} is not a #rrggbb color")


def render(text: str, values: dict[str, object], source: Path) -> str:
    def substitute(match: re.Match) -> str:
        key, filt = match.group(1), match.group(2)
        if key not in values:
            sys.exit(f"{source}: unknown palette key '{key}'")
        value = values[key]
        if filt is None:
            return str(value).lower() if isinstance(value, bool) else str(value)
        if filt not in FILTERS:
            sys.exit(f"{source}: unknown filter '{filt}'")
        if not (isinstance(value, str) and HEX_RE.match(value)):
            sys.exit(f"{source}: filter '{filt}' needs a color, '{key}' is {value!r}")
        return FILTERS[filt](value)

    return TOKEN_RE.sub(substitute, text)


def build() -> dict[Path, str]:
    values = flatten(tomllib.loads(PALETTE.read_text()))
    validate(values)
    outputs: dict[Path, str] = {}
    for template in sorted(TEMPLATES.rglob("*.tmpl")):
        rel = template.relative_to(TEMPLATES).with_suffix("")
        outputs[OUTPUT / rel] = render(template.read_text(), values, template)
    return outputs


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="only verify generated/ is current")
    args = parser.parse_args()

    outputs = build()

    if args.check:
        stale = [p for p, text in outputs.items() if not p.exists() or p.read_text() != text]
        for path in stale:
            print(f"out of date: {path.relative_to(THEME_DIR)}")
        return 1 if stale else 0

    for path, text in outputs.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        print(f"wrote {path.relative_to(THEME_DIR)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
