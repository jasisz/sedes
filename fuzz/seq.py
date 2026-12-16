#!/usr/bin/env python3
# seq.py N SEED SEDES [GSED]: regexes that are one sequence (bytes, sets, repetitions of a set, groups around
# them, `^` in front, `$` behind) and regexes one step away from being one, under `s` with every flag, on lines
# with many matches, matches that almost are, runs that end at the end of the line, and empty lines, against
# GNU sed.  A debug build asks the automaton at every match the loop of `s///g` makes and at its end, and at
# every answer of an anchored sequence.
import os, random, signal, subprocess, sys
n, seed, sedes = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
gsed = sys.argv[4] if len(sys.argv) > 4 else '/opt/homebrew/bin/gsed'
rnd = random.Random(seed); pick = rnd.choice
ENV = dict(os.environ, LC_ALL='C')
TMO = int(os.environ.get('TMO', '20'))
ALPHA = 'aab{} ;x1'
def one(): return pick(['a', 'b', '{', '}', ' ', ';', 'x', '1', '[ab]', '[vxa]', '[^}]', '[^;]', '[^ ]', '.', '[0-9]', '[^ab]', '[a-c]', '[{}]', '[^a;}]', '[^{} ]'])
def run_(): return pick(['a*', 'b*', '[^}]*', '[^;]*', '[^ ]*', '.*', '[ab]*', '[0-9]*', '[^ab]*', '[^{} ]*', ' *', '[^a;}]*', '[a-c]*', 'x*'])
def odd(): return pick(['a\\{0,1\\}', 'a\\{2\\}', '\\(a\\)*', 'a\\|b', '\\n', '\\(a*\\)\\{2\\}', 'a\\{1,\\}', '[ab]\\{0,2\\}', '\\<', '$', '^', 'a**', '\\(b\\)\\1'])
def regex():
    k = pick([1, 2, 2, 3, 3, 4, 5, 7])
    parts = []
    for i in range(k):
        r = rnd.random()
        parts.append(one() if r < 0.5 else run_() if r < 0.93 else odd())
    if rnd.random() < 0.2:
        # a run, bytes of its own set, then one that is not: the run gives them back (`[^;]*[ab];`)
        run, own, stop = pick([('[^;]*', ['[ab]', 'a', '[a-c]', 'x', '[^;}]', '}', '[^a;]'], [';', '$']), ('[ab]*', ['a', 'b', '[ab]'], ['[^ab]', ' ', ';', '$']),
                               ('[^ ]*', ['a', '[ab]', '}', '{', '[^ a]'], [' ', '$']), ('[0-9]*', ['1', '[0-9]'], ['[^0-9]', 'a', '$']), ('[^{} ]*', ['a', ';', '[ab]'], ['}', '[{}]', ' '])])
        g = [run] + [pick(own) for _ in range(pick([1, 1, 2, 3, 9]))] + [pick(stop)]
        at = rnd.randrange(len(parts) + 1)
        parts[at:at] = g
    if rnd.random() < 0.6 and parts[0].endswith('*'): parts.insert(0, one())
    # groups around runs of elements
    g = 0
    while rnd.random() < 0.45 and g < 4:
        a = rnd.randrange(len(parts)); b = rnd.randrange(a, len(parts))
        parts[a] = '\\(' + parts[a]; parts[b] = parts[b] + '\\)'; g += 1
    s = ''.join(parts)
    if rnd.random() < 0.3: s = '^' + s
    if rnd.random() < 0.3: s = s + '$'
    return s, s.count('\\(')
def chunk():
    r = rnd.random()
    if r < 0.35: return '{' + pick('vxTab') + ' ' + ''.join(pick('ab1 ') for _ in range(rnd.randint(0, 6))) + '}'
    if r < 0.5: return ''.join(pick('ab') for _ in range(rnd.randint(1, 12)))
    if r < 0.6: return ';' * rnd.randint(1, 3)
    if r < 0.7: return '{' + pick('vx') + ' ' + ''.join(pick('ab') for _ in range(rnd.randint(0, 40)))
    return ''.join(pick(ALPHA) for _ in range(rnd.randint(1, 8)))
def line():
    k = pick([0, 1, 2, 5, 12, 40, 150])
    return ''.join(chunk() for _ in range(k))
# A fuzzer killed from outside (guard, a killpg of its group) cannot kill its runs, which are sessions of their
# own: each run ends itself when the fuzzer is gone (a watcher of the parent kills the run's group) or after a
# CPU-time cap.
GUARD = 'ulimit -t %d; p=$PPID; (while kill -0 $p 2>/dev/null; do sleep 1; done; kill -KILL 0) </dev/null >/dev/null 2>&1 & '
def run(b, args, inp):
    # A script that never ends may print without end, in any sed: no more than 4 MB is taken, and such a run
    # counts as one that ran out of time.  Every run is a process group of its own, and at the timeout the
    # whole group is killed (the shell, the sed and `head`): no sed is left running behind the fuzzer.
    p = subprocess.Popen(['/bin/bash', '-c', GUARD % int(3 * TMO + 10) + 'set -o pipefail; "$0" "$@" | head -c 4000001', b] + args, stdin=subprocess.PIPE,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=ENV, start_new_session=True)
    try:
        out, err = p.communicate(inp, timeout=TMO)
    except subprocess.TimeoutExpired:
        out = None
    finally:
        try: os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError: pass
    if out is None:
        p.communicate()
        return ('timeout', b'', b'')
    if len(out) > 4000000: return ('timeout', b'', b'')
    return (p.returncode, out, err)
bad = same = ref = gto = 0
for i in range(n):
    r, g = regex()
    reps = ['', 'X', '<&>', '&&', '\\n', 'a']
    if g: reps += ['[\\1]', '\\%d' % g, '<\\%d|\\1>&' % g, '\\%d\\%d' % (rnd.randint(1, g), rnd.randint(1, g))] * 2
    flags = pick(['g', 'g', 'g', 'g', '', '2', '3g', '2g', 'gp', 'gI', 'gM', 'g', '5', 'p', 'gw /dev/stdout', '7g'])
    rep = pick(reps)
    s = 's/%s/%s/%s' % (r, rep, flags)
    # (in a loop a replacement that says the match twice doubles the line every time round, in any sed)
    calm = rep if rep.count('&') + rep.count('\\') < 2 else 'X'
    loop_s = 's/%s/%s/' % (r, calm)
    cmd = pick([s, s, s, s, s + ';s/a/b/;' + s, s + ';ta;s/^/N/;:a', 'H;$!d;x;' + s, '$!N;s/%s/%s/%s;P;D' % (r, calm, flags), ':a;' + loop_s + ';ta' if flags == 'g' and pick([0, 1]) else s,
                '/%s/!d' % r, s + ';s//Z/', s + ';s//Z/g', 'G;' + s, 'N;N;' + s])
    if os.environ.get('SEQ_GROWN'):
        # (SEQ_GROWN=1) only pattern spaces that have grown at their end since they last changed (`G`, `N`): the
        # searches of such an epoch go on from what the ones before found
        cmd = pick(['G;' + s, 'G;G;' + s, 'N;N;' + s, '$!N;s/%s/%s/%s;P;D' % (r, calm, flags), 'G;/%s/!d' % r, 'x;G;' + s,
                    ':a;$!N;/%s/!ba;%s' % (r, s), ':a;$!{N;/%s/!ba};%s' % (r, s), 'G;/%s/s//<&>/' % r, 'h;G;G;/%s/!s/^/-/;%s' % (r, s)])
    elif rnd.random() < 0.12:
        # an address that the regex of its `s` implies (or nearly): the same regex, a wider set, `.*` for a back-reference
        k = g + 1
        body = pick(['a*', '[ab]*', '[^ ]*', 'b', '[ab]', '.*', '[0-9]*'])
        mid = pick(['', ' ', 'x', '[^}]*', '}', '.'])
        rb = r.rstrip('$'); end = '$' if r.endswith('$') else ''
        sre = rb + '\\(' + body + '\\)' + mid + '\\%d' % k + end
        are = rb + '\\(' + body + '\\)' + mid + pick(['.*', '.*', body if body.endswith('*') else body + '*', '[ab]*', '[^b]*', '\\(.*\\)']) + end
        if rnd.random() < 0.3: sre, are = r, pick([r, r.replace('[ab]', '[a-c]'), r.replace('a', '[ab]', 1), r.replace('[^}]', '.')])
        tail = pick(['', '', ';s/a/A/', ';s//Q/', ';ta;s/$/!/;:a', ';/b/s//[&]/'])
        cmd = '/%s/s/%s/%s/%s%s' % (are, sre, pick(['X', '<&>', '[\\1]' if g else '&']), pick(['', 'g', '2', 'p']), tail)
    args = [cmd]
    if rnd.random() < 0.25: args = ['-n'] + args + ['-e', 'p']
    if rnd.random() < 0.1: args = ['-z'] + args
    if rnd.random() < 0.1: args = ['-s'] + args
    inp = '\n'.join(line() for _ in range(rnd.randint(1, 5))).encode() + (b'\n' if rnd.random() < 0.9 else b'')
    if os.environ.get('FUZZ_TRACE'): open(os.environ['FUZZ_TRACE'], 'w').write(repr((i, args, inp)))
    a = run(gsed, args, inp)
    if a[0] == 'timeout': gto += 1; continue
    b = run(sedes, args, inp)
    if b[2].startswith(b'sedes: refused'): ref += 1; continue
    if a[0] in (1, 4) and b[0] == 1 and not a[1] and not b[1]: same += 1; continue
    if a[0] not in (0,) and b[0] == a[0] and not b[1]: same += 1; continue
    if a[:2] != b[:2]:
        bad += 1
        if bad <= 10: print('DIFF', args, inp, '\n gnu:', a[:2], '\n our:', b[:2], b[2][:300])
    else: same += 1
print('seq seed %d: cases %d, same %d, sedes refuses %d, gnu timeout %d, DIFF %d' % (seed, n, same, ref, gto, bad))
sys.exit(1 if bad else 0)
