#!/usr/bin/env python3
# twice.py N SEED SEDES [GSED]: regexes with a back-reference that can match at many places of a line
# (a group of a fixed length at a fixed distance from its back-reference, and groups of any length),
# on lines long enough for the search to fail at many starts of one buffer, against GNU sed.
# With a debug build every start the pass tells and every "no" of the repeated bytes is checked
# against the twin (and with SEDES_BT_MEMO the backtracker's memory against the search without).
import os, random, subprocess, sys
n, seed, sedes = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
gsed = sys.argv[4] if len(sys.argv) > 4 else '/opt/homebrew/bin/gsed'
rnd = random.Random(seed); pick = rnd.choice
ENV = dict(os.environ, LC_ALL='C')
TMO = int(os.environ.get('TMO', '20'))
def fixed(): return pick(['a', 'b', '.', '[ab]', '[^ ]', 'ab', '..', '[a-c].', ' ', 'a\\|b', 'ab\\|ba', '[ab][ab][ab]'])
def loose(): return pick(['a*', '.*', '[ab]*', '[a-c][a-c]*', '[^ ]*', 'a\\{1,2\\}', '[ab]\\{2,\\}', 'b*a', ' *'])
def mid(): return pick(['', '', '', 'a', ' ', '.', '[^b]', 'x', '..', '.*', ' *', '[ab]*', 'a*', '\\(.\\)', '\\(b*\\)'])
def regex():
    pre = pick(['', '', '', '^', 'a', '.', '[ab]', ' ', 'b*', '.*', '[^ ]* ', 'x\\{0,1\\}', '\\(c\\)', '\\(a*\\)'])
    g = '\\(' + (fixed() if rnd.random() < 0.6 else loose()) + '\\)'
    k = pre.count('\\(') + 1
    m = mid()
    k2 = k + m.count('\\(')
    ref = '\\%d' % pick([k] * 4 + list(range(1, k2 + 1)))
    tail = pick(['', '', '', '$', 'a', ' ', '.', 'b*', '.*x', ref, '\\(.\\)\\%d' % (k2 + 1), ' *$'])
    return pre + g + m + ref + tail
def word(): return ''.join(pick('aaabbc') for _ in range(rnd.randint(1, pick([1, 2, 3, 5, 9]))))
def line():
    k = pick([0, 1, 3, 10, 30, 80, 200])
    s = pick([' ', ' ', '  ', 'x', ' x ']).join(word() for _ in range(k))
    if rnd.random() < 0.3: s += pick([' ', 'x', '']) + word() * 2
    return s
def run(b, args, inp):
    try:
        p = subprocess.run([b] + args, input=inp, env=ENV, capture_output=True, timeout=TMO)
        return (p.returncode, p.stdout, p.stderr)
    except subprocess.TimeoutExpired:
        return ('timeout', b'', b'')
bad = same = ref = gto = 0
for i in range(n):
    r = regex()
    cmd = pick(['s/%s/<&>/', 's/%s/<&>/g', 's/%s/[\\1]/g', '/%s/!d', 's/%s/X/2', 's/%s/X/3g', 's/%s/<&>/I', 's/%s/(&)/g;s/%s/{&}/g',
                ':a;N;$!ba;s/%s/<\\1>/g', '$!N;/%s/P;D', '$!N;s/%s/<&>/g;P;D', 's/%s/<&>/gp;s/b/a/;s/%s/[&]/g'])
    args = [cmd.replace('%s', r)]
    if rnd.random() < 0.3: args = ['-n'] + args + ['-e', 'p']
    inp = '\n'.join(line() for _ in range(rnd.randint(1, 5))).encode() + b'\n'
    a = run(gsed, args, inp)
    if a[0] == 'timeout': gto += 1; continue
    b = run(sedes, args, inp)
    if b[2].startswith(b'sedes: refused'): ref += 1; continue
    if a[0] not in (0,) and b[0] == a[0] and not b[1]: same += 1; continue
    if a[:2] != b[:2]:
        bad += 1
        if bad <= 10: print('DIFF', args, inp, '\n gnu:', a[:2], '\n our:', b[:2], b[2][:300])
    else: same += 1
print('twice seed %d: cases %d, same %d, sedes refuses %d, gnu timeout %d, DIFF %d' % (seed, n, same, ref, gto, bad))
sys.exit(1 if bad else 0)
