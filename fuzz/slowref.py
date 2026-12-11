#!/usr/bin/env python3
# slowref.py N SEED SEDES [GSED]: the time of back-references against GNU sed.  Regexes with groups of `.*` (and
# other long runs) and back-references to them, on buffers of many lines built by the script (`G;G;x`, `H;$!d;x`,
# `N;N`, `$!N;...;P;D`), lines of words, records `{v a|b}` and texts that stand again.  Every case: the output and
# the exit status compared (a difference is a DIFF), and the wall time of both.  At the end the worst ratios
# (sedes / GNU, over cases where one of them took 20 ms or more) and the cases themselves under fuzz/out/.
# A case where GNU sed runs out of time (TMO s) is not run; one where sedes alone does counts as a ratio of
# TMO / GNU's time (and is listed).
import os, random, resource, signal, subprocess, sys, time
n, seed, sedes = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
gsed = sys.argv[4] if len(sys.argv) > 4 else '/opt/homebrew/bin/gsed'
rnd = random.Random(seed); pick = rnd.choice
ENV = dict(os.environ, LC_ALL='C')
TMO = float(os.environ.get('TMO', '10'))
ONLY = int(os.environ['FUZZ_ONLY']) if os.environ.get('FUZZ_ONLY') else None
OUT_ONE = os.environ.get('FUZZ_ONLY_DIR', '.')
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'out', 'slowref-%d' % seed)
GROUP = ['.*', '.*', '.*', '..*', '.[^;]*', '[^ ]*', '[ab]*', '[^}]*', '[^|]*', '[a-z ]*', '.\\{1,\\}', '[^\\n]*']
SEP = [' ', '\\n', '{v ', '|', 'x', ';', '}', '[^ab]', '.', '-']
RUN = ['.*', '.*', '[^}]*', '[^;]*', '[ab]*', '[^ ]*', '[0-9]*', ' *', '\\n*', '[^\\n]*']
def regex():
    parts = []; g = 0; closed = []
    for _ in range(rnd.randint(2, 7)):
        r = rnd.random()
        if r < 0.3 and g < 3:
            g += 1; parts.append('\\(' + pick(GROUP) + '\\)'); closed.append(g)
        elif r < 0.5 and closed:
            parts.append('\\%d' % pick(closed))
        elif r < 0.75:
            parts.append(pick(SEP))
        else:
            parts.append(pick(RUN))
    if not any(p.startswith('\\') and p[1:].isdigit() for p in parts):
        if not closed:
            parts.insert(0, '\\(' + pick(GROUP) + '\\)'); closed.append(1)
            parts = ['\\(' + p[2:] if False else p for p in parts]
        parts.append(pick(SEP)); parts.append('\\%d' % pick(closed))
        if rnd.random() < 0.5: parts.append(pick(SEP))
    # group numbers by order of opening
    k = 0; out = []
    for p in parts:
        out.append(p)
    s = ''.join(out)
    if rnd.random() < 0.4: s = '^' + s
    if rnd.random() < 0.3: s = s + '$'
    return s, s.count('\\(')
WORDS = ['a', 'b', 'ab', 'ba', 'aab', 'x', 'bb', '-', 'a-', 'b-']
def line():
    r = rnd.random()
    if r < 0.4:
        return '{v ' + pick(WORDS + ['']) + '|' + ' '.join(pick(WORDS) for _ in range(rnd.randint(0, 4))) + '}'
    if r < 0.7:
        return ' '.join(pick(WORDS) for _ in range(rnd.randint(1, 8)))
    if r < 0.8:
        return pick(WORDS) * rnd.randint(1, 40)
    return ''.join(pick('ab {}|;x-.\n'[:-1]) for _ in range(rnd.randint(0, 30)))
# A fuzzer killed from outside (guard, a killpg of its group) cannot kill its runs, which are sessions of their
# own: each run ends itself when the fuzzer is gone (a watcher of the parent kills the run's group) or after a
# CPU-time cap.
GUARD = 'ulimit -t %d; p=$PPID; (while kill -0 $p 2>/dev/null; do sleep 1; done; kill -KILL 0) </dev/null >/dev/null 2>&1 & '
def run(b, args, inp, tmo):
    p = subprocess.Popen(['/bin/bash', '-c', GUARD % int(3 * tmo + 10) + 'set -o pipefail; "$0" "$@" | head -c 8000001', b] + args, stdin=subprocess.PIPE,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=ENV, start_new_session=True)
    r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
    try:
        out, err = p.communicate(inp, timeout=tmo)
    except subprocess.TimeoutExpired:
        out = None
    finally:
        try: os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError: pass
    p.wait()
    r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
    # (the CPU time of the run, the shell and `head` included: the machine may be loaded)
    dt = (r1.ru_utime - r0.ru_utime) + (r1.ru_stime - r0.ru_stime)
    if out is None:
        p.communicate()
        return ('timeout', b'', b'', tmo)
    if len(out) > 8000000: return ('timeout', b'', b'', dt)
    return (p.returncode, out, err, dt)
bad = same = ref = gto = 0; worst = []
for i in range(n):
    r, g = regex()
    rep = pick(['', 'X', '<&>', '[\\1]', '\\1', '&\\1'])
    flags = pick(['', 'g', 'g', 'p', '2'])
    s = 's/%s/%s/%s' % (r, rep, flags)
    build = pick(['/^{/{\nH\nd\n}\nG\nG\nx\n', 'G\nG\nx\n', 'H\n$!d\nx\n', 'N\nN\n', '$!N\n', '', 'G\n', 'H\nx\n'])
    tail = '\nP\nD\n' if build == '$!N\n' else ''
    script = build + (s if rnd.random() < 0.85 else '/%s/!d' % r) + tail
    args = ['-e', script]
    if rnd.random() < 0.2: args = ['-n'] + args + ['-e', 'p']
    lines = [line() for _ in range(rnd.randint(1, pick([8, 20, 40])))]
    # (`G;G;x` triples the hold space at every line it is run on: no more than 6 such lines)
    if 'G\nG' in build:
        k = 0
        for j, l in enumerate(lines):
            if build.startswith('/^{/') and l.startswith('{'): continue
            k += 1
            if k > 6: lines = lines[:j]; break
    inp = ('\n'.join(lines) + '\n').encode()
    if ONLY is not None:
        if i != ONLY: continue
        open(os.path.join(OUT_ONE, 'case.args'), 'w').write(repr(args)); open(os.path.join(OUT_ONE, 'case.in'), 'wb').write(inp)
    a = run(gsed, args, inp, TMO)
    if a[0] == 'timeout': gto += 1; continue
    b = run(sedes, args, inp, max(TMO, 50 * a[3]))
    if b[2].startswith(b'sedes: refused'): ref += 1; continue
    ratio = b[3] / max(a[3], 0.002)
    if max(a[3], b[3]) >= 0.02: worst.append((ratio, b[3], a[3], i, args, inp))
    if b[0] == 'timeout':
        bad += 1; print('TIMEOUT', i, args, len(inp), 'gnu %.3f s' % a[3]); continue
    if a[0] in (1, 4) and b[0] == 1 and not a[1] and not b[1]: same += 1; continue
    if a[:2] != b[:2]:
        bad += 1
        if bad <= 10: print('DIFF', i, args, inp[:300], '\n gnu:', a[:2][1][:300], '\n our:', b[:2][1][:300], b[2][:300])
    else: same += 1
worst.sort(key=lambda w: -w[0])
os.makedirs(OUT, exist_ok=True)
for j, w in enumerate(worst[:10]):
    print('ratio %7.2f  sedes %.3f s  gnu %.3f s  case %d  %r  input %d B' % (w[0], w[1], w[2], w[3], w[4], len(w[5])))
    with open(os.path.join(OUT, 'w%d.case' % j), 'w') as f: f.write(repr((w[4], w[5])) + '\n')
print('slowref seed %d: cases %d, same %d, sedes refuses %d, gnu timeout %d, DIFF %d' % (seed, n, same, ref, gto, bad))
sys.exit(1 if bad else 0)
