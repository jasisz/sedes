#!/usr/bin/env python3
# stress.py N SEED BIN...: back-references under and behind loops, on hold spaces of 2 to 800 records (the shapes of a
# look-up by key), each binary in turn: instructions and peak memory, summed, and the worst case against the first
# binary (give GNU sed first).  A different output is a DIFF; refusals are skipped; a run is ended at TMO seconds (20).
# The worst case of each binary, and every case that timed out, is kept in fuzz/out (w*, to*).  macOS: /usr/bin/time -l.
import os, random, subprocess, sys, tempfile, re as _re
n, seed, bins = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3:]
rnd = random.Random(seed); pick = rnd.choice
ENV = dict(os.environ, LC_ALL='C'); tmp = tempfile.mkdtemp(prefix='sedesmemo')
res = ['^\\(.*\\)\\n\\(.*\\n\\)*{v \\1|', '^\\([ab-]*\\) \\(.*\\n\\)*{v \\1|\\([^}]*\\)}', '^\\(.*\\)\\n\\({v [^|]*|[^}]*}\\n\\)*{v \\1|\\([^}]*\\)',
       '^\\([^ ]*\\) .*\\n\\(.*\\n\\)\\{2,\\}{v \\1|', '\\(a[ab-]*\\)\\( [^ ]*\\)* \\1', '^\\(.*\\)\\n\\(\\(.*\\)\\n\\)*{v \\1|\\(.*\\)}\\n\\(.*\\n\\)*{v \\4|',
       '^\\(.*\\)\\n\\(.*\\n\\)*{v \\1|.*}\\n\\(.*\\n\\)*{v \\1', '\\(b*\\)\\(a\\|b\\)*\\1$', '^\\(.*\\) \\(\\(.*\\) \\)*\\1\\n', '\\([ab]\\)\\([^}]*}\\n\\)*{v \\1\\1|',
       '^\\(.*\\)\\n\\(.*\\n\\)*{v -*\\1|', '^\\(..*\\)\\n\\(\\(.*\\n\\)*\\){v \\1|', '{v \\([ab-]*\\)|\\([^}]*}\\n\\)*{v \\1|', '^\\(.*\\)\\n\\(\\([^|]*|\\)*.*\\n\\)*{v \\1|', '\\(a*\\)\\(b\\|ab\\|a\\)*\\1c', '^\\([ab-]*\\) \\(\\(.*\\)\\n\\)\\+{v \\1|\\([^}]*\\)}\\(\\n.*\\)*$', '^\\(.*\\)\\n\\(.*\\n\\)*\\(.*\\n\\)*{v \\1|',
       '\\(a*\\)*b\\1', '\\(a\\|aa\\)*\\(b*\\)c\\2', '\\([ab]*\\)\\([ab]*\\)\\([ab]*\\)c\\1\\3', '\\(\\(a*\\)\\(b*\\)\\)* \\2\\3$', '^\\(.*\\)\\(.*\\)\\(.*\\)\\n\\3\\1x']
# A run is a session of its own; if the script is killed from outside, the run ends itself (a watcher of the
# parent kills its group) or at a CPU-time cap of 30 minutes.
GUARD = 'ulimit -t 1800; p=$PPID; (while kill -0 $p 2>/dev/null; do sleep 1; done; kill -KILL 0) </dev/null >/dev/null 2>&1 & '
def key(): return ''.join(pick('aab-') for _ in range(pick([0, 1, 1, 2, 2, 3, 5])))
def subj(): return ''.join(pick('aabbc _|.') for _ in range(rnd.randint(0, pick([5, 20, 120]))))
def run(b, args):
    import signal
    pr = subprocess.Popen(['/bin/bash', '-c', GUARD + 'exec /usr/bin/time -l "$0" "$@"', b] + args, env=ENV, stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
    try:
        so, se = pr.communicate(timeout=int(os.environ.get('TMO','20')))
    except subprocess.TimeoutExpired:
        os.killpg(pr.pid, signal.SIGKILL); pr.communicate(); raise
    try: os.killpg(pr.pid, signal.SIGKILL)  # the watcher of the parent
    except ProcessLookupError: pass
    class P: pass
    p = P(); p.stdout = so; p.stderr = se
    e = p.stderr.decode('latin1')
    if 'refused' in e: raise KeyError()
    i = int(_re.search(r'(\d+)\s+instructions retired', e).group(1)); m = int(_re.search(r'(\d+)\s+peak memory footprint', e).group(1))
    return p.stdout, i, m
tot = [[0, 0] for _ in bins]; worst = [(0, '') for _ in bins]; wm = [0 for _ in bins]; bad = 0; done = 0
for i in range(n):
    cmds = ['/^{/{\nH\nd\n}', 'G']
    if rnd.random() < 0.3: cmds.append('G')
    for _ in range(rnd.randint(1, 2)):
        re = pick(res)
        cmds.append(pick(['s/%s/<\\1>/', 's/%s/[&]/', 's/%s/\\1=\\2/p', '/%s/P', 's/%s/X/g', '/%s/!d']) % re)
    lines = ['{v %s|%s}' % (key(), subj()) for _ in range(rnd.randint(2, pick([40, 300, 800])))]
    for _ in range(rnd.randint(1, 4)): lines.append('%s %s' % (key(), subj()))
    f = os.path.join(tmp, 'in'); open(f, 'w').write('\n'.join(lines) + '\n')
    args = ['\n'.join(cmds), f]
    rs = []; to = []
    for b in bins:
        try:
            rs.append(run(b, args))
        except subprocess.TimeoutExpired:
            to.append(os.path.basename(b))
        except KeyError:
            rs = None; break
        except AttributeError:
            to.append(os.path.basename(b) + '(crash)')
    if rs is None: continue
    if to:
        print('TIMEOUT', to, repr(args[0])); d = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'out')
        open('%s/to%d.%d.sed' % (d, seed, i), 'w').write(args[0] + '\n'); os.system('cp %s %s/to%d.%d.in' % (f, d, seed, i)); continue
    done += 1
    for k, r in enumerate(rs):
        if r[0] != rs[0][0]: bad += 1; print('DIFF', bins[k], repr(args[0]))
        tot[k][0] += r[1]; tot[k][1] = max(tot[k][1], r[2])
        q = r[1] / rs[0][1]
        if q > worst[k][0]:
            worst[k] = (q, repr(args[0])[:90] + ' %d B' % os.path.getsize(f)); d = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'out')
            open('%s/w%d.%s.sed' % (d, seed, os.path.basename(bins[k])), 'w').write(args[0] + '\n'); os.system('cp %s %s/w%d.%s.in' % (f, d, seed, os.path.basename(bins[k])))
        wm[k] = max(wm[k], r[2] / rs[0][2])
print('cases', done, 'DIFF', bad)
for k, b in enumerate(bins):
    print('%-12s %8.1f M instr  peak max %6.1f MB  worst instr x%.2f  worst peak x%.2f  %s' % (os.path.basename(b), tot[k][0] / 1e6, tot[k][1] / 1e6, worst[k][0], wm[k], worst[k][1]))
