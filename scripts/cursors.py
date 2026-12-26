"""cursors.py FROM TO: copy an X cursor theme with only the sizes a tablet uses (24, 48) and without links."""
import pathlib, struct, sys
src, dst = map(pathlib.Path, sys.argv[1:]); dst.mkdir(parents=True)
for f in src.iterdir():
    d = f.read_bytes(); assert d[:4] == b'Xcur'
    head, version, n = struct.unpack_from('<III', d, 4); keep = []
    for i in range(n):
        kind, size, at = struct.unpack_from('<III', d, head + 12 * i)
        if kind != 0xfffd0002 or size in (24, 48):
            hl, _, _, _, w, h = struct.unpack_from('<6I', d, at) if kind == 0xfffd0002 else (0,) * 6
            keep.append((kind, size, d[at:at + hl + 4 * w * h] if hl else b''))
    keep = [k for k in keep if k[2]]; at = 16 + 12 * len(keep); toc = body = b''
    for kind, size, data in keep: toc += struct.pack('<III', kind, size, at + len(body)); body += data
    (dst / f.name).write_bytes(b'Xcur' + struct.pack('<III', 16, version, len(keep)) + toc + body)
