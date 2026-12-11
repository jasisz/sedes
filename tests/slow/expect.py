#!/usr/bin/env python3
# expect.py: writes tests/slow/expect.txt from GNU sed 4.10 (LC_ALL=C): for every NAME.sed with NAME.in, the
# length and the FNV-1a 64 of the output and the exit status, and the seconds GNU sed took (the bound of the
# test is a small multiple of it, see tests/slow.rs)
import glob, os, subprocess, time
d = os.path.dirname(os.path.abspath(__file__)); out = []
for f in sorted(glob.glob(d + '/*.sed')):
    n = os.path.basename(f)[:-4]
    t = time.time()
    r = subprocess.run(['/opt/homebrew/bin/gsed', '-f', f, d + '/' + n + '.in'], capture_output=True, env=dict(os.environ, LC_ALL='C'))
    dt = time.time() - t
    h = 0xcbf29ce484222325
    for b in r.stdout: h = ((h ^ b) * 0x100000001b3) & 0xffffffffffffffff
    out.append('%s %d %016x %d %.3f' % (n, len(r.stdout), h, r.returncode, dt))
open(d + '/expect.txt', 'w').write('\n'.join(out) + '\n')
print('\n'.join(out))
