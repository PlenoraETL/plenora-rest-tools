"""I test Rust stanno in file figli `*_tests.rs` dichiarati sotto `#[cfg(test)]`, mai dentro il prodotto.

Un file di prodotto (`crates/*/src/**/*.rs` che non finisce in `_tests.rs`) non contiene `#[test]`
ne' un modulo `mod ... {` sotto `#[cfg(test)]`; dichiara i test con `#[cfg(test)] mod nome;` o
`#[cfg(test)] #[path = "..._tests.rs"] mod nome;`. Convenzione di famiglia (storage, database).
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
TEST_ATTRIBUTE = re.compile(r'^\s*#\[(?:tokio::|proptest::)?test(?:\([^]]*\))?\]', re.M)
INLINE_MODULE = re.compile(r'^#\[cfg\(test\)\]\s*\n\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{', re.M)
CHILD_MODULE = re.compile(r'^#\[cfg\(test\)\]\s*\n(?:\s*#\[path\s*=\s*"[^"\n]+"\]\s*\n)?\s*mod\s+(\w+)\s*;', re.M)


def check(root=ROOT):
    offenders = []
    files = sorted(root.glob('crates/*/src/**/*.rs'))
    children = set()
    for path in files:
        if path.name.endswith('_tests.rs') or path.name == 'property_tests.rs':
            continue
        source = path.read_text(encoding='utf-8')
        for name in CHILD_MODULE.findall(source):
            children.add((path.parent, name))
        if INLINE_MODULE.search(source) or TEST_ATTRIBUTE.search(source):
            offenders.append(path.relative_to(root).as_posix())
    if offenders:
        raise ValueError('test dentro file di prodotto: ' + ', '.join(offenders))
    product = sum(1 for p in files if not p.name.endswith('_tests.rs'))
    print(f'PASS disposizione dei test Rust: {product} file di prodotto, {len(files) - product} file di test')


if __name__ == '__main__':
    try:
        check()
    except ValueError as error:
        print(error, file=sys.stderr)
        sys.exit(1)
