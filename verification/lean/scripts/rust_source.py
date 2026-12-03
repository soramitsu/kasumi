"""Token matching for the small Rust fragments translated by the proof check."""

import argparse
import difflib
import hashlib
import json
import re
from pathlib import Path

PROJECT = Path(__file__).resolve().parents[1]
ROOT = PROJECT.parents[1]

# Preserve string literals as tokens so that comments or braces inside logging
# and error strings cannot masquerade as command logic. Lifetime ticks are
# separate from character literals. Rust block comments can nest.
TOKEN = re.compile(r'''(?P<trivia>\s+|//[^\n]*)|(?P<block>/\*)|(?:br|r)(?P<hash>\#*)".*?"(?P=hash)|b?"(?:\\.|[^"\\])*"|b?'(?:\\(?:u\{[\da-fA-F_]+\}|x[\da-fA-F]{2}|.)|[^'\\\n])'|[a-zA-Z_][a-zA-Z_0-9]*|[0-9]+|::|=>|->|&&|\|\||!=|==|<=|>=|\.\.|.''', re.S)
BLOCK_MARK = re.compile(r'/\*|\*/')


def tokens(source):
    pos = 0
    result = []
    while pos < len(source):
        tok = TOKEN.match(source, pos)
        pos = tok.end()
        if tok.lastgroup == 'block':
            depth = 1
            for mark in BLOCK_MARK.finditer(source, pos):
                depth += 1 if mark[0] == '/*' else -1
                if depth == 0:
                    pos = mark.end()
                    break
            else:
                raise ValueError("unterminated Rust block comment")
        elif tok.lastgroup != 'trivia':
            result.append(tok[0])
    return result


class Cursor:
    def __init__(self, items):
        self.items = items
        self.pos = 0

    def take(self, snippet):
        expected = tokens(snippet)
        if self.items[self.pos:self.pos + len(expected)] == expected:
            self.pos += len(expected)
            return True
        return False

    def expect(self, snippet):
        if not self.take(snippet):
            raise ValueError(f"expected {snippet!r}, found {self.items[self.pos:self.pos + 12]}")

    def word(self):
        if self.pos >= len(self.items) or not re.fullmatch(r'[A-Za-z_][A-Za-z0-9_]*', self.items[self.pos]):
            raise ValueError(f"expected identifier at token {self.pos}")
        self.pos += 1
        return self.items[self.pos - 1]

    def string(self):
        value = self.items[self.pos]
        if not (value.startswith('"') and value.endswith('"')):
            raise ValueError(f"expected string, found {value}")
        self.pos += 1
        return value

    def done(self):
        if self.pos != len(self.items):
            raise ValueError(f"unexpected tokens {self.items[self.pos:self.pos + 15]}")


def body(source, decl):
    """Get a unique function/enum body after its declaration."""
    needle = tokens(decl)
    starts = [i + len(needle) for i, x in enumerate(source)
              if x == needle[0] and source[i:i + len(needle)] == needle]
    if len(starts) != 1:
        raise ValueError(f"expected one declaration for {decl}, found {len(starts)}")
    opening = source.index('{', starts[0])
    depth = 1
    for i in range(opening + 1, len(source)):
        depth += (source[i] == '{') - (source[i] == '}')
        if depth == 0:
            return source[opening + 1:i]
    raise ValueError(f"unclosed {decl}")


def reviewed_body(items, decl, digest):
    """Fence a manually reviewed, effectful caller surrounding a translated fragment."""
    serialized = json.dumps(body(items, decl), separators=(',', ':')).encode()
    if hashlib.sha256(serialized).hexdigest() != digest:
        raise ValueError(f"{decl} changed; review caller wiring against the Lean projection")


def read(relative):
    return tokens((ROOT / relative).read_text())


def write_or_check(module, source):
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--check', action='store_true')
    mode.add_argument('--write', action='store_true')
    opts = parser.parse_args()
    dest = PROJECT / "Kasumi" / (module + ".lean")
    if opts.write:
        dest.write_text(source)
    else:
        old = dest.read_text()
        if old != source:
            raise SystemExit("".join(difflib.unified_diff(old.splitlines(True), source.splitlines(True),
                                                          fromfile=str(dest), tofile="current Rust")))
