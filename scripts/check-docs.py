#!/usr/bin/env python3
"""Fail if docs/ quotes a line of code that is neither in this repository nor in the patches."""
import pathlib, re, sys
root = pathlib.Path(__file__).resolve().parent.parent
norm = lambda s: re.sub(r'\s+', ' ', s).strip()
have = {norm(l[1:]) for p in root.glob('patches/*.patch') for l in p.read_text(errors='replace').splitlines() if l[:1] == '+'}
have |= {norm(l) for p in [*root.glob('app/rust/src/*.rs'), *root.glob('app/android/app/src/main/java/**/*.java')] for l in p.read_text().splitlines()}
bad = [f'{d.name}: {l}' for d in root.glob('docs/*.md') for b in re.findall(r'```(?:java|c|rust)\n(.*?)```', d.read_text(), re.S)
       for l in b.splitlines() if norm(l) and not l.startswith('// ') and norm(l) not in have]
print('\n'.join(bad) or 'every quoted line exists'); sys.exit(bool(bad))
