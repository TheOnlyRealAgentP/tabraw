#!/usr/bin/env python3
"""make_dng.py PICTURE OUT.dng : a raw photo with a Bayer pattern made from any picture, so tests need nobody's camera files."""
import struct, sys
import numpy as np
from PIL import Image
im = Image.open(sys.argv[1]).convert('RGB'); im = im.resize((4000, 4000 * im.height // im.width // 2 * 2), Image.LANCZOS)
v = np.asarray(im).astype(np.float32) / 255; v = np.where(v <= .04045, v / 12.92, ((v + .055) / 1.055) ** 2.4)
M = np.array([[.4124, .3576, .1805], [.2126, .7152, .0722], [.0193, .1192, .9505]])             # sRGB to XYZ (D65)
C = np.array([[.9, -.25, -.1], [-.45, 1.3, .15], [-.08, .2, .65]])                                # XYZ to this made-up camera
cam = v @ (C @ M).T; neutral = (C @ M) @ np.ones(3); h, w = v.shape[:2]
raw = np.empty((h, w), np.float32); raw[0::2, 0::2] = cam[0::2, 0::2, 0]; raw[0::2, 1::2] = cam[0::2, 1::2, 1]; raw[1::2, 0::2] = cam[1::2, 0::2, 1]; raw[1::2, 1::2] = cam[1::2, 1::2, 2]
BLACK, WHITE = 512, 16383; raw = raw * .55 * (WHITE - BLACK); raw += np.random.default_rng(1).normal(0, 1, raw.shape) * np.sqrt(np.maximum(raw, 1)) * .8 + BLACK
data = np.clip(raw, 0, WHITE).astype('<u2').tobytes()
sr = lambda xs: b''.join(struct.pack('<ii', round(x * 10000), 10000) for x in xs)
s = lambda t: t.encode() + b'\0'
tags = sorted([(254, 4, 1, struct.pack('<I', 0)), (256, 4, 1, struct.pack('<I', w)), (257, 4, 1, struct.pack('<I', h)), (258, 3, 1, struct.pack('<H', 16)), (259, 3, 1, struct.pack('<H', 1)),
  (262, 3, 1, struct.pack('<H', 32803)), (271, 2, 7, s('TabRaw')), (272, 2, 5, s('Test')), (273, 4, 1, None), (274, 3, 1, struct.pack('<H', 1)), (277, 3, 1, struct.pack('<H', 1)), (278, 4, 1, struct.pack('<I', h)),
  (279, 4, 1, struct.pack('<I', len(data))), (284, 3, 1, struct.pack('<H', 1)), (306, 2, 20, s('2026:12:25 12:00:00')), (33421, 3, 2, struct.pack('<HH', 2, 2)), (33422, 1, 4, bytes([0, 1, 1, 2])),
  (50706, 1, 4, bytes([1, 4, 0, 0])), (50707, 1, 4, bytes([1, 1, 0, 0])), (50708, 2, 12, s('TabRaw Test')), (50714, 3, 1, struct.pack('<H', BLACK)), (50717, 4, 1, struct.pack('<I', WHITE)),
  (50721, 10, 9, sr(C.flatten())), (50728, 5, 3, sr(neutral / neutral.max())), (50778, 3, 1, struct.pack('<H', 21))])
extra = b''; body = b''; at = 8 + 2 + 12 * len(tags) + 4
pads = [t[3] if t[3] else b'\0' * 4 for t in tags]; start = at + sum(len(p) + len(p) % 2 for p in pads if len(p) > 4)
for (tag, typ, n, val) in tags:
    val = struct.pack('<I', start) if val is None else val
    if len(val) > 4: ref = struct.pack('<I', at + len(extra)); extra += val + b'\0' * (len(val) % 2)
    else: ref = val.ljust(4, b'\0')
    body += struct.pack('<HHI', tag, typ, n) + ref
open(sys.argv[2], 'wb').write(b'II*\0' + struct.pack('<I', 8) + struct.pack('<H', len(tags)) + body + b'\0' * 4 + extra + data); print(w, h, start)
