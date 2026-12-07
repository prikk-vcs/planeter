#!/usr/bin/env python3
"""Fetch one release file and check it against its published `.sha256` (and against `--expect HEX` when the caller holds the value, as
`prikk.sha256` does for prikk). Standard library only. The looks download nothing themselves: the caller runs this, names the result.

    fetch.py OWNER/REPO TAG ASSET DIR [--expect HEX] [--extract]

Downloads https://github.com/OWNER/REPO/releases/download/TAG/ASSET and ASSET.sha256 into DIR (a new or empty directory, never the repository's
tree), refuses on any difference, prints the sha256 and the files, and with --extract unpacks a .tar.gz there (members that would leave DIR are
refused). `--self-test` runs the tests of its own parsing and exits."""
import argparse, hashlib, pathlib, re, sys, tarfile, urllib.request


def published(text):
    """The hex digest in a `.sha256` file: `HEX  NAME`, or `HEX` alone, or `SHA256 (NAME) = HEX`; anything else is refused."""
    for line in text.strip().splitlines():
        m = re.fullmatch(r"([0-9a-fA-F]{64})(\s+\*?\S+)?", line.strip()) or re.fullmatch(r"SHA256 \(.+\) = ([0-9a-fA-F]{64})", line.strip())
        if m:
            return m.group(1).lower()
    raise ValueError("no sha256 in the published file")


if "--self-test" in sys.argv:
    import unittest

    class Parsing(unittest.TestCase):
        H = "ab" * 32

        def test_the_usual_form(self):
            self.assertEqual(published(f"{self.H}  planeter-x.tar.gz\n"), self.H)

        def test_bare_and_bsd_forms(self):
            self.assertEqual(published(self.H), self.H)
            self.assertEqual(published(f"SHA256 (x) = {self.H}"), self.H)

        def test_garbage_is_refused(self):
            with self.assertRaises(ValueError):
                published("not a digest")

        def test_a_short_digest_is_refused(self):
            with self.assertRaises(ValueError):
                published("abcd  x")

    sys.argv = [sys.argv[0]]
    unittest.main(verbosity=1)


def get(url):
    with urllib.request.urlopen(url, timeout=300) as r:
        return r.read()


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("repo")
    p.add_argument("tag")
    p.add_argument("asset")
    p.add_argument("directory")
    p.add_argument("--expect")
    p.add_argument("--extract", action="store_true")
    a = p.parse_args()
    d = pathlib.Path(a.directory)
    d.mkdir(parents=True, exist_ok=True)
    if any(d.iterdir()):
        sys.exit(f"{d} is not empty")
    base = f"https://github.com/{a.repo}/releases/download/{a.tag}/{a.asset}"
    data = get(base)
    got = hashlib.sha256(data).hexdigest()
    want = published(get(base + ".sha256").decode())
    if got != want:
        sys.exit(f"{a.asset}: sha256 {got} is not the published {want}")
    if a.expect and got != a.expect.lower():
        sys.exit(f"{a.asset}: sha256 {got} is not the expected {a.expect}")
    (d / a.asset).write_bytes(data)
    print(f"{a.asset}: sha256 {got} = the published .sha256" + (" = the expected value" if a.expect else ""))
    if a.extract:
        with tarfile.open(d / a.asset) as t:
            for m in t.getmembers():
                if not (d / m.name).resolve().is_relative_to(d.resolve()) or m.issym() or m.islnk():
                    sys.exit(f"refused member {m.name}")
            t.extractall(d, filter="data")
    print("\n".join(sorted(str(x.relative_to(d)) for x in d.rglob("*") if x.is_file())))


main()
