#!/usr/bin/env python3
# leave.py N SEED SEDES [GSED]: regexes with a loop around a group, then a text, a second loop and a
# back-reference (what `can_leave` reads), on small subjects over few bytes, against GNU sed.
# With SEDES_BT_MEMO set and a debug build, the backtracker's memory is compared with the search without.
import os, random, subprocess, sys
n, seed, sedes = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
gsed = sys.argv[4] if len(sys.argv) > 4 else '/opt/homebrew/bin/gsed'
rnd = random.Random(seed); pick = rnd.choice
ENV = dict(os.environ, LC_ALL='C')
# LINES: the most lines of an input (6; more, and one regex is asked many times in a process)
LINES = int(os.environ.get('LINES', '6'))
# TMO: seconds a run may take (10; the debug build with its second search needs more on long inputs)
TMO = int(os.environ.get('TMO', '10'))
def atom(): return pick(['a', 'b', '-', ';', 'ab', '.', '[ab]', '[^;]', 'a*', '.*', '[ab]*', '-*', ';*', 'b\\{1,2\\}'])
def seq(k): return ''.join(atom() for _ in range(rnd.randint(0, k)))
def grp(): return '\\(' + pick(['.*', '[ab]*', 'a*', '[^;]*', 'a', 'ab*', '.', '..*', '[ab-]*']) + '\\)'
def regex():
    g = [grp()]
    r = pick(['^', '']) + g[0] + seq(1) + pick([';', '\\n', ''])
    ng = 1
    body = pick(['.*;', '[^;]*;', '.*\\n', 'a*;', '[ab]*-', '.', '[^;]*', seq(2) + ';'])
    if rnd.random() < 0.3:
        body = '\\(' + body + '\\)'
    r += '\\(' + body + '\\)' + pick(['*', '*', '\\{0,3\\}', '\\{1,\\}', '\\{2\\}'])
    r += pick(['', 'a', '-', ';', 'ab', '{v', 'b-'])
    r += pick(['', '-*', 'a*', '[ab]*', ';*', '.*', '[^;]*', '-*a*'])
    r += pick(['\\1', '\\1', '\\1\\1', 'a\\1', '\\1;', '\\1' + seq(1)])
    r += pick(['', '', '|', ';', '$', seq(2)])
    return r
def subj():
    k = pick([3, 8, 20, 60, 300])
    return ''.join(pick('aaabb-;;  \n') for _ in range(rnd.randint(0, k)))
def run(b, args, inp):
    try:
        p = subprocess.run([b] + args, input=inp, env=ENV, capture_output=True, timeout=TMO)
        return (p.returncode, p.stdout, p.stderr)
    except subprocess.TimeoutExpired:
        return ('timeout', b'', b'')
bad = same = ref = gto = 0
for i in range(n):
    r = regex()
    cmd = pick(['s/%s/<&>/', 's/%s/[\\1]/g', '/%s/!d', 's/%s/<\\1|\\2>/', 's/%s/X/2', ':a;N;$!ba;s/%s/<\\1>/', '$!N;/%s/P;D'])
    args = [cmd % r]
    inp = '\n'.join(subj() for _ in range(rnd.randint(1, LINES))).encode() + b'\n'
    a = run(gsed, args, inp)
    if a[0] == 'timeout': gto += 1; continue
    b = run(sedes, args, inp)
    if b[2].startswith(b'sedes: refused'): ref += 1; continue
    if a[0] not in (0,) and b[0] == a[0] and not b[1]: same += 1; continue
    if a[:2] != b[:2]:
        bad += 1
        if bad <= 10: print('DIFF', args, inp, '\n gnu:', a[:2], '\n our:', b[:2], b[2][:300])
    else: same += 1
print('leave seed %d: cases %d, same %d, sedes refuses %d, gnu timeout %d, DIFF %d' % (seed, n, same, ref, gto, bad))
sys.exit(1 if bad else 0)
