#!/usr/bin/env python3
# fifo.py SED N SEED: a worker protocol (a line in, a verdict out) over two FIFOs with sed -u: a line in, a line out, N times;
# lines of 1 byte to 200 kB; a verdict that does not come in 20 s is a HANG
import os, sys, random, subprocess, select, tempfile, time
sed, n, seed = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]); rnd = random.Random(seed)
d = tempfile.mkdtemp(prefix='sedesfifo'); fi, fo = d + '/in', d + '/res'; os.mkfifo(fi); os.mkfifo(fo)
script = 's/^\\(.\\)\\(.*\\)$/\\2\\1/;h;s/.*//;x'   # one line out for one line in, hold space used
p = subprocess.Popen('exec "%s" -u -e \'%s\' < "%s" > "%s"' % (sed, script, fi, fo), shell=True, env=dict(os.environ, LC_ALL='C'))
w = os.open(fi, os.O_WRONLY); r = os.open(fo, os.O_RDONLY)
t0 = time.time(); bad = 0
for i in range(n):
    k = rnd.choice([1, 2, 10, 150, 150, 150, 4096, 65536, 65537, 200000]) if rnd.random() < 0.1 else rnd.randint(1, 300)
    line = bytes(rnd.choice(b'abc {}|~;') for _ in range(min(k, 64))) * (k // 64 + 1); line = line[:k]
    data = line + b'\n'; exp = line[1:] + line[:1] + b'\n'
    # written as the shell's printf does it: one write (the kernel may take it in parts)
    off = 0; got = b''; deadline = time.time() + 20
    while len(got) < len(exp):
        ws = [w] if off < len(data) else []
        rr, ww, _ = select.select([r], ws, [], max(0, deadline - time.time()))
        if not rr and not ww: break
        if ww:
            try: os.set_blocking(w, False); off += os.write(w, data[off:off + 65536])
            except BlockingIOError: pass
        if rr:
            b = os.read(r, 1 << 20)
            if not b: break
            got += b
    if got != exp:
        bad += 1; print('HANG or DIFF at', i, 'len', k, 'got', len(got), 'of', len(exp), 'sed alive', p.poll() is None); break
os.close(w)
try: rc = p.wait(timeout=10)
except subprocess.TimeoutExpired: rc = 'HANG AT EOF'; p.kill(); bad += 1
print(os.path.basename(sed), 'round trips', i + 1, 'bad', bad, 'exit', rc, '%.1f s' % (time.time() - t0))
