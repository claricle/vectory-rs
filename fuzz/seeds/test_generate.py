import tempfile
import unittest
from pathlib import Path

from generate import generate


class SeedGenerationTest(unittest.TestCase):
    def test_both_sources_rejection_seeds_and_decoded_attributes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            fixtures, shared = root / "fixtures", root / "shared"
            fixtures.mkdir()
            shared.mkdir()
            valid = b'<svg><path d="M0 0L1 2" transform="translate(1&#32;2)"/></svg>'
            malformed = b'<svg><path d="bad" transform="bad"/><'
            (fixtures / "valid.svg").write_bytes(valid)
            (shared / "malformed.svg").write_bytes(malformed)
            (shared / "duplicate.svg").write_bytes(valid)
            output = root / "corpus"
            counts = generate([fixtures, shared], output)
            self.assertEqual(counts, dict.fromkeys(
                ("parse_svg", "parse_path", "parse_transform", "svg_to_vim"), 2))
            contents = lambda target: {p.read_bytes() for p in (output / target).iterdir()}
            self.assertEqual(contents("parse_svg"), {valid, malformed})
            self.assertEqual(contents("svg_to_vim"), {valid, malformed})
            self.assertEqual(contents("parse_path"), {b"M0 0L1 2", b"bad"})
            self.assertEqual(contents("parse_transform"), {b"translate(1 2)", b"bad"})
            before = sorted(p.relative_to(output) for p in output.rglob("*") if p.is_file())
            generate([shared, fixtures], output)
            self.assertEqual(before, sorted(
                p.relative_to(output) for p in output.rglob("*") if p.is_file()))

    def test_missing_source_fails_instead_of_running_unseeded(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            with self.assertRaisesRegex(ValueError, "no SVG seeds"):
                generate([root / "missing"], root / "out")

    def test_missing_grammar_seeds_fails(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "empty.svg").write_text("<svg/>")
            with self.assertRaisesRegex(ValueError, "no seeds extracted for parse_path"):
                generate([root], root / "out")
