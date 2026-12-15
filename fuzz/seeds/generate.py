"""Build content-addressed libFuzzer corpora from the supplied SVG directories."""

import argparse
import hashlib
from pathlib import Path
from xml.parsers import expat

TARGETS = ("parse_svg", "parse_path", "parse_transform", "svg_to_vim")


def generate(sources, output):
    corpora = {target: set() for target in TARGETS}
    for source in sources:
        files = sorted(source.rglob("*.svg"))
        if not files:
            raise ValueError(f"no SVG seeds in {source}")
        for path in files:
            data = path.read_bytes()
            # Keep malformed XML as well: rejection is part of the contract.
            corpora["parse_svg"].add(data)
            corpora["svg_to_vim"].add(data)

            def attributes(_name, attrs):
                for name, value in attrs.items():
                    if name == "d":
                        corpora["parse_path"].add(value.encode("utf-8"))
                    elif name in ("transform", "gradientTransform", "patternTransform"):
                        corpora["parse_transform"].add(value.encode("utf-8"))

            parser = expat.ParserCreate()
            parser.StartElementHandler = attributes
            try:
                parser.Parse(data, True)
            except expat.ExpatError:
                # Attributes seen before the XML error still make useful seeds.
                pass

    for target, seeds in corpora.items():
        if not seeds:
            raise ValueError(f"no seeds extracted for {target}")
        directory = output / target
        directory.mkdir(parents=True, exist_ok=True)
        for data in sorted(seeds):
            (directory / hashlib.sha256(data).hexdigest()).write_bytes(data)
    return {target: len(seeds) for target, seeds in corpora.items()}


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("sources", nargs="+", type=Path)
    args.add_argument("--output", type=Path, default=Path("fuzz/corpus"))
    options = args.parse_args()
    for target, count in generate(options.sources, options.output).items():
        print(f"{target}: {count} seeds")
