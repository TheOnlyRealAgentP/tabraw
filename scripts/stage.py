"""stage.py BUILD DEPS SERVER_LIB NDK STAGE: copy every library the app needs into one folder with names Android accepts.
Plug-ins get their folder in front of their name; plugins.txt says where the program expects each."""
import os, pathlib, re, subprocess, sys
build, deps, server, ndk, stage = map(pathlib.Path, sys.argv[1:])
tools = next((ndk / 'toolchains/llvm/prebuilt').iterdir()) ; out = stage / 'lib/arm64-v8a'
extra = {'libomp.so': next(tools.glob('lib/clang/*/lib/linux/aarch64/libomp.so')), 'libc++_shared.so': tools / 'sysroot/usr/lib/aarch64-linux-android/libc++_shared.so'}
needed = lambda f: re.findall(r'NEEDED.*\[(.*)\]', subprocess.run([tools / 'bin/llvm-readelf', '-d', f], capture_output=True, text=True, check=True).stdout)
android = lambda n: re.sub(r'\.so\.(\d+)$', r'_\1.so', n)   # as long as before, so it can be replaced in place
home = str(pathlib.Path.home()).encode(); neutral = (b'/build' + b'_' * len(home))[:len(home)]   # no user names in the app
files, plugins = {}, []
for f in ('libdarktable.so', 'libdarktable_main.so'): files[f] = build / 'bin' / f
files['libtabraw.so'] = server; files['libgioopenssl.so'] = deps / 'plugins/glib-networking/libgioopenssl.so'
root = build / 'lib/darktable'
for f in sorted(root.rglob('*.so')):
    at = f.relative_to(root); name = 'libdt_' + '_'.join(at.parts[:-1]).replace('plugins_', '') + '_' + f.name[3:]
    files[name] = f; plugins.append(f'{at} {name}')
todo = list(files.values()) + [out / 'libpixbufloader-svg.so']; system = set()
while todo:
    for n in needed(todo.pop()):
        if n in files: continue
        f = extra.get(n, deps / 'lib' / n)
        if f.exists(): files[n] = f; todo.append(f)
        else: system.add(n)
unknown = system - {'libc.so', 'libm.so', 'libdl.so', 'liblog.so', 'libandroid.so', 'libjnigraphics.so', 'libz.so'}
assert not unknown, f'missing: {unknown}'
renamed = {n.encode(): android(n).encode() for n in files if android(n) != n}
for name, f in files.items():
    to = out / android(name); subprocess.run([tools / 'bin/llvm-strip', '--strip-unneeded', '-o', to, f.resolve()], check=True)
    data = new = to.read_bytes(); new = new.replace(home, neutral)
    for a, b in renamed.items(): new = new.replace(a + b'\0', b + b'\0')
    if new != data: to.write_bytes(new)
(stage / 'run/plugins.txt').write_text('\n'.join(plugins) + '\n')
print(len(files), 'libraries,', len(plugins), 'plug-ins; from the system:', *sorted(system))
