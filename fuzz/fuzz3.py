#!/usr/bin/env python3
"""Three-way fuzz in POSIX-only territory: GNU sed, BSD sed, sedes.
   fuzz3.py N SEED [SEDES [GSED [BSDSED]]]
Only what POSIX defines: BRE/ERE without GNU operators (no \\< \\> \\b \\B \\` \\'
\\+ \\? \\| \\w \\s, no I/M flags, no empty alternatives, no doubled repetition,
anchors only at the ends, back-references only in BRE), commands of POSIX,
input ending in a newline.  The contract stays "sedes = GNU"; BSD is a third
opinion:  GNU = BSD != sedes is a sedes bug, sedes = BSD != GNU points at GNU.
Each disagreement is printed with its class."""
import os, random, subprocess, sys
n = int(sys.argv[1]); seed = int(sys.argv[2])
here = os.path.dirname(os.path.abspath(__file__))
sedes = sys.argv[3] if len(sys.argv) > 3 else os.path.join(here, '..', 'target', 'release', 'sedes')
gsed = sys.argv[4] if len(sys.argv) > 4 else '/opt/homebrew/bin/gsed'
bsd = sys.argv[5] if len(sys.argv) > 5 else '/usr/bin/sed'
rnd = random.Random(seed)
pick = rnd.choice

def atom(ere, depth, st):
    r = rnd.random()
    if r < 0.40: return pick('aaabbc')
    if r < 0.50: return '.'
    if r < 0.62: return pick(['[ab]', '[^a]', '[a-c]', '[[:alpha:]]', '[[:space:]]', '[^ ]', '[b ]', '[[:digit:]_]'])
    if r < 0.67 and not ere and st['closed']: return '\\%d' % pick(st['closed'])
    if depth > 0 and st['n'] < 4:
        st['n'] += 1; me = st['n']
        st['open'].append(me)
        body = alt(ere, depth - 1, st) if ere else seq(ere, depth - 1, st)
        st['open'].pop(); st['closed'].append(me)
        return ('(%s)' if ere else '\\(%s\\)') % body
    return pick('abc')

def piece(ere, depth, st):
    a = atom(ere, depth, st)
    r = rnd.random()
    if r < 0.22: return a + '*'
    if ere and r < 0.30: return a + '+'
    if ere and r < 0.38: return a + '?'
    if r < 0.46:
        lo = rnd.randint(0, 2); q = pick(['%d' % max(lo, 1), '%d,' % lo, '%d,%d' % (lo, lo + rnd.randint(0, 2) + (lo == 0))])
        return a + (('{%s}' if ere else '\\{%s\\}') % q)
    return a

def seq(ere, depth, st):
    return ''.join(piece(ere, depth, st) for _ in range(rnd.randint(1, 3)))

def alt(ere, depth, st):
    k = 1 if rnd.random() < 0.6 else rnd.randint(2, 3)
    if k == 1: return seq(ere, depth, st)
    # groups closed in one branch are not referenced from another (ERE has no references anyway)
    return '|'.join(seq(ere, depth, st) for _ in range(k))

def regex(ere):
    st = {'n': 0, 'open': [], 'closed': []}
    r = alt(ere, 2, st) if ere else seq(ere, 2, st)
    if ere and '|' in r and rnd.random() < 0.9: pass
    else:
        if rnd.random() < 0.15: r = '^' + r
        if rnd.random() < 0.15: r = r + '$'
    return r, st['n']

def subject():
    return ''.join(pick('aaabbbcc  _.1') for _ in range(rnd.randint(0, 9)))

def case():
    ere = rnd.random() < 0.5
    r, ng = regex(ere)
    lines = [subject() for _ in range(rnd.randint(1, 6))]
    inp = ('\n'.join(lines) + '\n').encode()
    k = rnd.random()
    if k < 0.55:
        rep = pick(['<&>', 'X', '', '[&]'] + (['<\\1>', '[\\1|&]'] if ng >= 1 else []) + (['<\\1|\\2>'] if ng >= 2 else []))
        fl = pick(['', '', 'g', 'g', '2', 'p', '3'])
        sc = 's/%s/%s/%s' % (r, rep, fl)
    elif k < 0.65: sc = '/%s/d' % r
    elif k < 0.72: sc = '/%s/,/%s/!d' % (r, regex(ere)[0])
    elif k < 0.80: sc = '$!N;s/%s/<&>/;P;D' % r
    elif k < 0.86: sc = 'H;$!d;x;s/%s/<&>/g' % r
    elif k < 0.92: sc = ':a\ns/%s/X/2\nta' % r if False else 's/%s/X/;t\ns/$/!/' % r
    else: sc = '/%s/{h;s//<&>/;G;}' % r
    args = (['-E'] if ere else []) + (['-n'] if 'p' == sc[-1:] and rnd.random() < 0.5 else []) + ['-e', sc]
    return args, inp

def run(b, args, inp):
    try:
        p = subprocess.run([b] + args, input=inp, capture_output=True, timeout=5, env={'LC_ALL': 'C', 'PATH': '/usr/bin:/bin'})
        return (p.returncode, p.stdout, p.stderr)
    except subprocess.TimeoutExpired:
        return ('timeout', b'', b'')

cnt = {}
def note(k): cnt[k] = cnt.get(k, 0) + 1
for i in range(n):
    args, inp = case()
    g = run(gsed, args, inp); b = run(bsd, args, inp); s = run(sedes, args, inp)
    if s[2].startswith(b'sedes: refused'):
        note('sedes refuses'); continue
    key = lambda x: (x[0] != 0, x[1]) if x[0] != 0 else (False, x[1])
    G, B, S = (g[0] != 0, g[1] if g[0] == 0 else b''), (b[0] != 0, b[1] if b[0] == 0 else b''), (s[0] != 0, s[1] if s[0] == 0 else b'')
    if G == B == S:
        note('all agree' if not G[0] else 'all reject'); continue
    if G == B: c = 'SEDES-BUG  gnu=bsd!=sedes'
    elif S == B: c = 'GNU-ODD    sedes=bsd!=gnu'
    elif S == G: c = 'bsd-odd    gnu=sedes!=bsd'
    else: c = 'ALL-DIFFER'
    if G[0] != B[0] or G[0] != S[0]: c += ' (accept/reject)'
    note(c)
    print(c, args, [inp], '\n  gnu:', g[:2], g[2][:80], '\n  bsd:', b[:2], b[2][:80], '\n  our:', s[:2], s[2][:80])
print('seed %d cases %d:' % (seed, n), ', '.join('%s %d' % kv for kv in sorted(cnt.items())))
