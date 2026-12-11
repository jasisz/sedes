#!/usr/bin/env python3
# pipe.py SED...: line-by-line ping-pong over pipes with -u: what each sed has written before it is given the next line
import subprocess, sys, os, select, time
scripts = ['p', 's/a/b/', '$!N;P;D', 'N;P;D', '$p', '$!d', 'n;p', 'a\\\nX', 'i\\\nX', 'w /dev/stdout', '2q', '2Q', 'G', 'x;G', '/a/{N;s/\\n/+/}',
           '$!{N;D}', 'c\\\nZ', 'y/a/b/', '=', 'l', 'P;D', 'H;$!d;x', '1!G;h;$!d', 's/.*/&/w /dev/stdout', 'n', 'N', '$d', '2,3p', '/b/,$p', '2,$!d', '0~2p', '$!N;$!D',
           ':a\ns/a/b/\nta', 'n;n;p', 'N;N;P;D', 's/$/x/;P;D', 'p;p', 'x;p;x', '/a/!d', 'D', 'd', 'h;n;G', 'r /dev/null', 'e' if False else 'p;d']
lines = [b'a1\n', b'b2\n', b'a3\n', b'c4\n', b'a5', ]
def run(sed, opts, sc):
    p = subprocess.Popen([sed, '-u'] + opts + [sc], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=dict(os.environ, LC_ALL='C'), bufsize=0)
    out = []
    fd = p.stdout.fileno(); os.set_blocking(fd, False)
    def drain(t):
        got = b''; end = time.time() + t
        while True:
            r, _, _ = select.select([fd], [], [], max(0, end - time.time()))
            if not r: break
            try: b = os.read(fd, 65536)
            except BlockingIOError: continue
            if not b: break
            got += b; end = time.time() + 0.03
        return got
    for l in lines:
        try: p.stdin.write(l)
        except BrokenPipeError: out.append(b'<EPIPE>'); break
        out.append(drain(0.12))
    try: p.stdin.close()
    except BrokenPipeError: pass
    try: p.wait(timeout=5)
    except subprocess.TimeoutExpired: p.kill(); out.append(b'<HANG AT EOF>')
    out.append(drain(0.1)); out.append(str(p.returncode).encode())
    return out
bad = 0
for opts in ([], ['-n'], ['-s'], ['-z']):
    for sc in scripts:
        res = [run(s, opts, sc) for s in sys.argv[1:]]
        if any(r != res[0] for r in res[1:]):
            bad += 1; print('DIFF', opts, repr(sc))
            for s, r in zip(sys.argv[1:], res): print('   ', os.path.basename(s), r)
print('scripts', len(scripts) * 4, 'DIFF', bad)
