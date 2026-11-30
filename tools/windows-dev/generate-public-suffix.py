#!/usr/bin/env python3
"""Generate the portable Windows rule table from the locked psl crate's data/rules.txt."""
import argparse
import gzip
from pathlib import Path

import idna

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("source", type=Path, help="psl 2.1.249 data/rules.txt")
parser.add_argument("output", type=Path, help="assets/public-suffix/rules-2.1.249.txt.gz")
args = parser.parse_args()

rules = set()
for rule in args.source.read_text(encoding="utf-8").splitlines():
    if rule.startswith("!"):
        prefix = "!"
    elif rule.startswith("*."):
        prefix = "*."
    else:
        prefix = ""
    domain = rule[len(prefix):]
    rules.add(rule)
    if not domain.isascii():
        # The desktop URL parser hands the resolver ASCII IDN labels.
        rules.add(prefix + idna.encode(domain, uts46=True).decode("ascii"))

# The generated psl matcher takes a named child ahead of its parent's
# wildcard, even when the named child only has rules farther below it.
literal_children = set()
for rule in rules:
    labels = rule.removeprefix("!").removeprefix("*.").split(".")
    for i in range(len(labels) - 1):
        if "*." + ".".join(labels[i + 1:]) in rules:
            literal_children.add("+" + ".".join(labels[i:]))

data = ("\n".join(sorted(rules | literal_children)) + "\n").encode("utf-8")
args.output.write_bytes(gzip.compress(data, compresslevel=9, mtime=0))
print(f"{len(rules)} rules including IDN aliases, {len(data)} bytes before compression")
