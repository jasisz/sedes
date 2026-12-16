#!/usr/bin/env python3
"""Differential fuzz of sedes against GNU sed.

  fuzz.py MODE N SEED [SEDES [GSED]]     MODE: re | cmd | run | grow | look | far

A case is one script and one input; both seds run it with LC_ALL=C and must
give the same stdout and exit status.  Outcomes: same, both reject the script,
sedes refuses (allowed, counted), DIFF (a bug).  A script GNU rejects and
sedes runs is a DIFF too.  (After gsed-patch/fuzz/fuzz.py.)"""
import os, random, subprocess, sys, tempfile

mode, n, seed = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
here = os.path.dirname(os.path.abspath(__file__))
sedes = sys.argv[4] if len(sys.argv) > 4 else os.path.join(here, '..', 'target', 'release', 'sedes')
gsed = sys.argv[5] if len(sys.argv) > 5 else '/opt/homebrew/bin/gsed'
rnd = random.Random(seed)
ENV = dict(os.environ, LC_ALL='C')
ENV.pop('COLS', None); ENV.pop('POSIXLY_CORRECT', None)
tmp = tempfile.mkdtemp(prefix='sedesfuzz')

def pick(xs): return rnd.choice(xs)

import ctypes, struct, time
_libproc = ctypes.CDLL('/usr/lib/libproc.dylib') if sys.platform == 'darwin' else None
def footprint(pid):
    if _libproc is None: return 0
    buf = ctypes.create_string_buffer(512)
    if _libproc.proc_pid_rusage(pid, 2, buf) != 0: return 0
    return struct.unpack_from('<Q', buf.raw, 16 + 7 * 8)[0]

# ---------- regexes ----------
def atom(ere, depth, ngroups):
    r = rnd.random()
    if r < 0.38: return pick('aaabbc')
    if r < 0.44: return '.'
    if r < 0.54: return pick(['[ab]', '[^a]', '[a-c]', '[^ab]', '[]a]', '[a-]', '[[:alpha:]]', '[[:space:]b]', '[^[:upper:]]', '[b-b]', '[[.a.]c]', '[[=b=]]', '[\\n]', '[^\\n]', '[a|]', '[*.]'])
    if r < 0.58: return pick(['\\w', '\\W', '\\s', '\\S'])
    if r < 0.66: return pick(['^', '$', '\\<', '\\>', '\\b', '\\B', '\\`', "\\'"])
    if r < 0.70: return pick(['\\n', ' ', '|', '\\.', '\\*', '\\[', '\\\\', '{', '}', '\\q', 'A', '_', ',', '/'.replace('/', '\\/')])
    if r < 0.76 and ngroups[0] > 0: return '\\' + str(rnd.randint(1, min(ngroups[0] + 1, 3)))
    if r < 0.80: return pick(['*', '\\{1\\}' if not ere else '{1}', '+', '?', '\\+', '\\?', '(', ')', '\\(', '\\)', '\\|', '\\{', '\\}'])
    if depth <= 0: return pick('ab')
    inner = regex(ere, depth - 1, ngroups)
    ngroups[0] += 1
    return ('(%s)' if ere else '\\(%s\\)') % inner

def quant(ere):
    r = rnd.random()
    b = (lambda s: s) if ere else (lambda s: s.replace('{', '\\{').replace('}', '\\}'))
    if r < 0.45: return '*'
    if r < 0.60: return '+' if ere else '\\+'
    if r < 0.75: return '?' if ere else '\\?'
    return b(pick(['{0}', '{1}', '{2}', '{0,1}', '{1,2}', '{0,2}', '{1,3}', '{2,}', '{0,}', '{,2}', '{1,}', '{2,3}', '{3}']))

def branch(ere, depth, ngroups):
    out = ''
    for _ in range(rnd.choice([0, 1, 1, 2, 2, 3, 4])):
        a = atom(ere, depth, ngroups)
        if rnd.random() < 0.3: a += quant(ere)
        if rnd.random() < 0.04: a += quant(ere)
        out += a
    return out

def regex(ere, depth=2, ngroups=None):
    if ngroups is None: ngroups = [0]
    r = branch(ere, depth, ngroups)
    while rnd.random() < 0.22:
        r += ('|' if ere else '\\|') + branch(ere, depth, ngroups)
    return r

def subject(upper=False):
    s = ''.join(pick('aaabbbcc |_.') for _ in range(rnd.choice([0, 1, 2, 3, 3, 4, 5, 6, 8, 12])))
    if rnd.random() < 0.05:
        # a long one: the scanners work in blocks of 64 bytes
        s = s[:3] + pick(['a', 'b', 'ab', 'a ', 'c', 'ba', '.']) * rnd.randint(30, 150) + s[3:]
        if rnd.random() < 0.3: s = pick(['a', 'b', 'c', ' ']) * rnd.randint(60, 200) + s
    if upper and rnd.random() < 0.5: s = ''.join(c.upper() if rnd.random() < 0.4 else c for c in s)
    return s

def delim_escape(s, d='/'):
    return s  # generators never emit a bare delimiter

def re_case():
    ere = rnd.random() < 0.4
    opts = ['-E'] if ere else []
    re1 = regex(ere)
    fl = pick(['', '', '', 'g', 'g', '2', 'p', 'I', 'M', 'gI', 'gM', '3g', 'MI', 'w /dev/stdout'])
    afl = pick(['', '', '', 'I', 'M'])
    rep = pick(['<&>', '<&>', '[\\1]', '<&|\\1|\\2>', '<\\2|\\1>', '', 'X', '\\n&', '<\\3\\1>', '&&'])
    pre = pick(['', '', '', 'N;', 'N;N;', '$!N;', 'G;', 'H;x;', '1h;G;'])
    form = rnd.randint(0, 9)
    if form <= 4: body = 's/%s/%s/%s' % (re1, rep, fl)
    elif form == 5: body = '/%s/%sp' % (re1, afl)
    elif form == 6: body = '/%s/%s{s//%s/%s\n}' % (re1, afl, rep, pick(['', 'g', '2']))
    elif form == 7: body = '/%s/%s,/%s/%sd' % (re1, afl, regex(ere, 1), afl)
    elif form == 8: body = 's/%s/%s/%s;s//[&]/%s' % (re1, rep, fl if not fl.startswith('w') else '', pick(['', 'g']))
    else: body = '\\,%s,%s!s/%s/%s/g' % (re1.replace(',', '.'), afl, regex(ere, 1), rep)
    if rnd.random() < 0.12: opts.append('-n'); body += ';p' if rnd.random() < 0.5 else ''
    z = rnd.random() < 0.06
    if z: opts.append('-z')
    upper = 'I' in fl or 'I' in afl
    lines = [subject(upper) for _ in range(rnd.randint(4, 14))]
    sep = '\0' if z and rnd.random() < 0.7 else '\n'
    text = sep.join(lines) + (sep if rnd.random() < 0.9 else '')
    return opts + [pre + body], [text.encode()]

# ---------- commands ----------
def small_re():
    return pick(['a', 'b', '^a', 'b$', 'a*', 'ab', '[ab]c', '^$', 'c', ' ', '^.', 'x', 'a.*b', '\\(a\\)\\1', '^[^a]*$'])

def addr():
    r = rnd.random()
    one = lambda: pick(['1', '2', '3', '5', '$', '/%s/' % small_re(), '/%s/I' % small_re(), '2~2', '1~3', '0~2', '\\,%s,' % small_re()])
    if r < 0.35: return ''
    if r < 0.70: a = one()
    elif r < 0.75: a = '0,/%s/' % small_re()
    else: a = one() + ',' + pick([one(), one(), '+1', '+2', '~2', '~3', '4', '$'])
    if rnd.random() < 0.15: a += pick(['!', ' !', '! '])
    return a

def simple_cmd(lab):
    r = rnd.random()
    if r < 0.30:
        return 's/%s/%s/%s' % (small_re(), pick(['X', '<&>', '', '[\\1]' if False else 'Y&', '\\n']), pick(['', '', 'g', '2', 'p', 'gp', 'I', 'w ' + os.path.join(tmp, 'w1')]))
    if r < 0.62: return pick(['p', 'p', 'd', 'D', 'N', 'N', 'n', 'G', 'H', 'g', 'h', 'x', 'P', '=', 'l', 'l 5', 'l 1', 'l 0', 'z', 'F'])
    if r < 0.68: return pick(['q', 'q3', 'Q', 'Q 2', 'q 0'])
    if r < 0.74: return 'y/%s/%s/' % pick([('abc', 'xyz'), ('a', 'b'), ('ab', 'ba'), ('a\\nb', 'b a'), ('\\/a', 'x\\\\'), ('aa', 'xy')])
    if r < 0.82: return pick(['a', 'i', 'c']) + pick([' text', '\\\ntext', '\\\nt1\\\nt2', ' two words', '\\  kept', ' a\\tb', '\\text'])
    if r < 0.86: return pick(['w ' + os.path.join(tmp, 'w1'), 'w ' + os.path.join(tmp, 'w2'), 'W ' + os.path.join(tmp, 'w1'), 'w /dev/stdout', 'r ' + os.path.join(tmp, 'r1'), 'r /nonexistent'])
    if r < 0.93: return pick(['b', 't', 'T', 'b e%d' % lab, 't e%d' % lab, 'T e%d' % lab])
    return pick(['$!N', '$!d', '$d', '1d', '2q', '#c', 'v'])

def cmd_case():
    parts = []
    lab = 0
    for _ in range(rnd.randint(1, 6)):
        a = addr()
        r = rnd.random()
        if r < 0.12:
            inner = '\n'.join(addr() + simple_cmd(lab) for _ in range(rnd.randint(1, 3)))
            parts.append('%s{\n%s\n}' % (a, inner))
        elif r < 0.17:
            parts.append(':l%d\ns/%s/%s/\nt l%d' % (lab, pick(['aa', 'a b', '^ ', 'cc']), pick(['a', 'b', '']), lab))
        elif r < 0.20:
            parts.append('$!{\nN\nb l%dx\n}\n:l%dx' % (lab, lab))
        else:
            parts.append(a + simple_cmd(lab))
        lab += 1
    script = '\n'.join(parts) + '\n' + '\n'.join(':e%d' % i for i in range(lab))
    opts = []
    if rnd.random() < 0.3: opts.append('-n')
    if rnd.random() < 0.15: opts.append('-s')
    if rnd.random() < 0.08: opts.append('-z')
    if rnd.random() < 0.08: opts.append('-u')
    if rnd.random() < 0.05: opts += ['-l', pick(['3', '8', '1', '0'])]
    if rnd.random() < 0.3:
        k = rnd.randint(1, len(parts))
        script_args = ['-e', '\n'.join(parts[:k]), '-e', '\n'.join(parts[k:] + [':e%d' % i for i in range(lab)])]
        if not parts[k:]: script_args = ['-e', script]
    else:
        script_args = [script] if not opts or rnd.random() < 0.5 else ['-e', script]
    z = '-z' in opts
    sep = '\0' if z and rnd.random() < 0.7 else '\n'
    files = []
    for _ in range(pick([1, 1, 1, 2, 3])):
        lines = [subject() for _ in range(rnd.randint(0, 7))]
        t = sep.join(lines)
        if lines and rnd.random() < 0.85: t += sep
        files.append(t.encode())
    return opts + script_args, files

# ---------- runs of commands that do nothing unless their regex matches ----------
def run_re():
    r = rnd.random()
    if r < 0.55: return pick(['a', 'b', '^a', 'b$', 'ab', '[ab]c', '^$', 'c', ' ', 'x', 'a.*b', '^[^a]*$', 'cc', '^b', 'c$', '_', 'a|', '\\.', 'bb*c', '^ *b', 'a a', 'q', 'zz*', '^c', '[_.]$'])
    if r < 0.70: return pick(['\\(a\\)\\1', '\\(b*\\)c\\1', '^\\(.\\).*\\1$', '\\(a\\|b\\)\\1', '\\([ab]\\) \\1'])
    if r < 0.80: return pick(['\\<a', 'b\\>', 'a\\b', '\\Bc', '^', '$', 'a\\|b', '\\(a\\)\\|c', 'a\\{2\\}', '\\w\\W'])
    return regex(False, 1)

def run_cmds(depth, lab):
    out = []
    for _ in range(rnd.randint(2, 10) if depth else rnd.randint(1, 4)):
        r = rnd.random()
        afl = pick(['', '', '', '', 'I', 'M'])
        if r < 0.40:
            out.append('s/%s/%s/%s' % (run_re(), pick(['X', '<&>', '', 'Y&', '&&', 'a', 'b', ' ']), pick(['', '', '', 'g', '2', 'p', 'I', 'M', 'gI'])))
        elif r < 0.58:
            out.append('/%s/%s%s' % (run_re(), afl, pick(['p', 'd', '=', 'x', 'G', 'H', 'h', 's//<&>/', 's//[&]/g', 'b e%d' % lab, 't e%d' % lab, 'D', 'N', 's/a/A/', 'y/ab/ba/', '!p', '!s//Z/'])))
        elif r < 0.66 and depth:
            out.append('/%s/%s{' % (run_re(), afl)); out.extend(run_cmds(depth - 1, lab)); out.append('}')
        elif r < 0.78:
            out.append(pick(['t e%d' % lab, 't', 't m%d' % lab, 'T e%d' % lab, ':m%d' % lab, 't e%d' % lab]))
        elif r < 0.88:
            out.append(pick(['s//[&]/', 's//<&>/g', '//p', '//!d', '//s//_/', 's//\\n/2', '//{\np\n}']))
        elif r < 0.93:
            out.append(pick(['2,3s/%s/Q/' % run_re(), '$!N', 'x', 'G', 'p', '1d', 'b e%d' % lab, '2!s/%s/W/' % run_re(), '1,/%s/s/%s/V/' % (run_re(), run_re())]))
        else:
            out.append('s/%s/%s/' % (run_re(), pick(['X', '&&'])))
    return out

def run_case():
    opts = ['-n'] if rnd.random() < 0.3 else []
    if rnd.random() < 0.1: opts.append('-s')
    cmds = run_cmds(2, 0)
    script = '\n'.join(cmds)
    if ':m0' not in cmds: script += '\n:m0'
    script += '\n:e0'
    if '-n' in opts: script += '\np'
    files = []
    for _ in range(pick([1, 1, 1, 2])):
        lines = [subject(rnd.random() < 0.2) for _ in range(rnd.randint(3, 40))]
        t = '\n'.join(lines)
        if rnd.random() < 0.9: t += '\n'
        files.append(t.encode())
    return opts + [script], files

def grow_test():
    r = rnd.random()
    afl = pick(['', '', '', 'I', 'M'])
    if r < 0.45: return '/%s/%s%s' % (run_re(), afl, pick(['p', '=', 'H', 'h', '!p', 's//<&>/', 'P', 'l', 'i\\\nI']))
    if r < 0.60: return 's/%s/%s/%s' % (run_re(), pick(['X', '<&>', '', '&&']), pick(['', 'g', '2', 'p']))
    if r < 0.70: return pick(['//p', 's//[&]/', '//!p'])
    if r < 0.80: return '/%s/%s{\n/%s/p\n}' % (run_re(), afl, run_re())
    return '/%s/%s!s/%s/W/' % (run_re(), afl, run_re())

def grow_case():
    """The pattern space grows at its end (N, G) between regex tests: loops
    of N with tests that mostly fail, and straight runs of N and G."""
    opts = ['-n'] if rnd.random() < 0.3 else []
    if rnd.random() < 0.1: opts.append('-s')
    cmds = []
    most = 60
    if rnd.random() < 0.6:
        # (a substitution in the loop can double the pattern space each time round)
        most = pick([14, 14, 30])
        cmds.append(':a')
        n = pick(['N', '$!N', 'N', '$!{\nN\n}'])
        cmds.append(n)
        for _ in range(rnd.randint(1, 5)): cmds.append(grow_test())
        # (a loop that ends only by its regex goes on for ever once N no longer reads)
        ends = ['$!ba', '$!ba', '/%s/!{\n$!ba\n}' % run_re(), '$!ba\ns/\\n/,/g', '/%s/{\nP\nD\n}\n$!ba' % run_re()]
        if n == 'N': ends += ['/%s/!ba' % run_re()] * 2
        cmds.append(pick(ends))
        for _ in range(rnd.randint(0, 2)): cmds.append(grow_test())
    else:
        if rnd.random() < 0.5: cmds.append(pick(['1h', 'H', '1!H', 'x\nG\nx']))
        for _ in range(rnd.randint(3, 14)):
            r = rnd.random()
            if r < 0.30: cmds.append(pick(['$!N', 'N', '$!N', '2,5N']))
            elif r < 0.45: cmds.append(pick(['G', 'G', 'H', '/%s/G' % run_re(), 'x', 'y/ab/ba/', 'D', 'P']))
            else: cmds.append(grow_test())
    script = '\n'.join(cmds)
    files = []
    for _ in range(pick([1, 1, 1, 2])):
        lines = [subject(rnd.random() < 0.2) for _ in range(rnd.randint(3, most))]
        t = '\n'.join(lines)
        if rnd.random() < 0.9: t += '\n'
        files.append(t.encode())
    return opts + [script], files

def look_case():
    """Lookups in a long pattern space: lines of {v KEY|VALUE} are gathered
    in the hold space, then each other line gets them appended (G) and
    regexes with back-references and loops look a key up in them."""
    key = lambda: ''.join(pick('aab-') for _ in range(pick([0, 1, 1, 2, 2, 3])))
    opts = ['-n'] if rnd.random() < 0.3 else []
    res = ['^\\([ab-]*\\) \\(.*\\)\\n.*{v \\1|\\([^}]*\\)}.*', '^\\(.*\\) .*\\n.*{v \\1|', '^\\([^ ]*\\).*{v \\1|\\([^}]*\\)}', '\\(a[ab]*\\).*\\1',
           '^\\(.\\)\\(.\\).*\\2\\1', '.*\\(ab*\\).*\\1$', '^\\([ab-]*\\) .*\\n.*{v .*|\\([^}]*\\)}.*', '\\n.*{v \\([ab-]*\\)|.*{v \\1|', '^\\(.*\\)\\n.*\\1',
           '\\([ab-][ab-]\\)[^|]*\\1', '{v \\(.*\\)|.*}\\n{v \\1', '^\\([^ ]*\\) \\([^ ]*\\).*\\n.*\\2.*\\1', '\\(b\\).*\\1.*\\1', '^\\(.*\\)\\n\\(.*\\n\\)*{v \\1|', '.*|\\(.*\\)}.*\\1']
    cmds = ['/^{/{\nH\nd\n}', 'G']
    for _ in range(rnd.randint(1, 3)):
        r = rnd.random()
        re = pick(res) if rnd.random() < 0.85 else run_re()
        if r < 0.6: cmds.append('s/%s/%s/%s' % (re, pick(['<\\1>', '[&]', '\\1=\\2', 'X', '\\1']), pick(['', '', 'g', 'p', '2', 'M'])))
        elif r < 0.8: cmds.append('/%s/%s' % (re, pick(['p', '!d', 's//<&>/', 's/\\n.*//', 'P'])))
        else: cmds.append(pick(['s/\\n.*//', 'P', 'x', 'G', 'h']))
    lines = []
    for _ in range(rnd.randint(2, 40)):
        lines.append('{v %s|%s}' % (key(), subject()))
        if rnd.random() < 0.1: lines.append('%s %s' % (key(), subject()))
    for _ in range(rnd.randint(1, 8)): lines.append('%s %s' % (key(), subject()))
    return opts + ['\n'.join(cmds)], [('\n'.join(lines) + '\n').encode()]

def far_case():
    r"""A back-reference to a group's text behind a loop, a second loop and
    a run of bytes before it: `\n.*{v \(-[0-9]*\)|\2}` (`leave_far`).
    Long holds of records whose texts share long starts, records that
    are almost the shape (no `{v`, a `-` missing, other bytes in the
    digits), and loops whose set holds bytes of what follows."""
    stem = ''.join(pick('ab-:') for _ in range(rnd.randint(0, 12)))
    text = lambda: stem[:rnd.randint(0, len(stem))] + ''.join(pick('ab-:}|') for _ in range(pick([0, 1, 2, 3, 6])))
    num = lambda: '-' * pick([1, 1, 1, 0, 2]) + ''.join(pick('0123456789' * 3 + 'a|') for _ in range(pick([0, 1, 2, 4])))
    def rec():
        r = rnd.random()
        if r < 0.75: return '{v %s|%s}' % (num(), text())
        if r < 0.85: return '%s|%s}' % (pick(['x', '{', '{v', 'v -1', '']), text())
        return '{v %s %s|%s}' % (num(), num(), text())
    res = ['^\\([^ ]*\\) \\(.*\\)\\n.*{v \\(-[0-9]*\\)|\\2}.*$', '^\\([^ ]*\\) \\(.*\\)\\n.*{v \\(-[0-9]*\\)|\\2}',
           '^[^ ]* \\(.*\\)\\n.*{v \\([-0-9]*\\)|\\1}', '^[^ ]* \\(.*\\)\\n.*v\\([^|]*\\)|\\1', '^[^ ]* \\(.*\\)\\n.*{\\([^}]*\\)\\1}',
           '^[^ ]* \\(.*\\)\\n.*{v \\(-[0-9]\\)*|\\1}', '^[^ ]* \\(.*\\)\\n.*{v -[ab0-9]*|\\1}', '^[^ ]* \\(.*\\)\\n.*{v[ -]*[0-9]*|\\1}.*',
           '\\([ab]b*\\)\\n.*{v -[0-9]*|\\1}', '^\\([^ ]*\\) \\(.*\\)\\n.*{\\(v -[0-9]*\\)|\\2}.*\\3', '^[^ ]* \\(.*\\)\\n.*\\n.*{v -[0-9]*|\\1}',
           '^\\(.\\)[^ ]* \\(.*\\)\\n.*{v \\1*-[0-9]*|\\2}', '^[^ ]* \\(.*\\)\\n.*{v -[0-9|]*|\\1}', '^[^ ]* \\(.*\\)\\n.*{v -[0-9]*|\\1\\(}\\|$\\)',
           '^[^ ]* \\(.*\\)\\n\\(.*\\){v -\\([0-9]*\\)|\\1}\\(.*\\)$', '^[^ ]* \\(.*\\)\\n.*\\({v -[0-9]*|\\1}\\)*$', '^[^ ]* \\([^ ]*\\) \\(.*\\)\\n.*{v -[0-9]*|\\1\\2}']
    cmds = ['/^{\\|^[x{v]/{\nH\nd\n}', 'G']
    for _ in range(rnd.randint(1, 2)):
        re = pick(res)
        r = rnd.random()
        if r < 0.7: cmds.append('s/%s/%s/%s' % (re, pick(['<\\1|\\2>', '[&]', '\\1=\\2', 'X', '<\\3>']), pick(['', '', 'g', 'p', 'I', 'M'])))
        else: cmds.append('/%s/%s' % (re, pick(['p', '!d', 's//<&>/'])))
    cmds.append(pick(['s/\\n.*//', 'P', 's/^/./']))
    lines = [rec() for _ in range(rnd.randint(4, 120))]
    if rnd.random() < 0.3: lines.append('x' * 70)
    for _ in range(rnd.randint(1, 6)):
        t = text() if rnd.random() < 0.5 else pick(lines).split('|', 1)[-1].rstrip('}')
        lines.insert(rnd.randint(0, len(lines)), '%s %s' % (pick(['k', 'ab', 'b']), t) + (' ' + text() if rnd.random() < 0.2 else ''))
    opts = ['-n'] if rnd.random() < 0.2 else []
    return opts + ['\n'.join(cmds)], [('\n'.join(lines) + '\n').encode()]


# A case must not outlive the fuzzer: when the fuzzer is ended (a guard, a
# kill of the chain it runs in) it kills the sed it is waiting for, and a
# sed whose fuzzer was killed outright stops by itself at 30 s of CPU.
import resource, signal
child = [None]
def limit_child():
    resource.setrlimit(resource.RLIMIT_CPU, (30, 30))
def ended(sig, frame):
    p = child[0]
    if p is not None and p.poll() is None:
        try: p.kill()
        except OSError: pass
    sys.exit(128 + sig)
for sg in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
    signal.signal(sg, ended)

def run(binary, args, files):
    for f in ('w1', 'w2'):
        try: os.unlink(os.path.join(tmp, f))
        except OSError: pass
    names = []
    for i, f in enumerate(files):
        p = os.path.join(tmp, 'in%d' % i)
        open(p, 'wb').write(f); names.append(p)
    # (a script can grow its pattern space without end, s/a*/\n/g;D, or
    # print without end: a run is ended at 10 s, 512 MB or 16 MB of output,
    # whichever sed it is, and the case is not counted)
    one = len(files) == 1 and rnd_stdin[0]
    po, pe = os.path.join(tmp, 'out'), os.path.join(tmp, 'err')
    with open(po, 'wb') as fo, open(pe, 'wb') as fe, (open(names[0], 'rb') if one else open(os.devnull, 'rb')) as fi:
        p = subprocess.Popen([binary] + args + ([] if one else names), stdin=fi, stdout=fo, stderr=fe, env=ENV, preexec_fn=limit_child)
        child[0] = p
        t0 = time.time()
        while True:
            try:
                p.wait(timeout=0.05)
                break
            except subprocess.TimeoutExpired:
                if time.time() - t0 > 10 or footprint(p.pid) > 512 << 20 or os.path.getsize(po) > 16 << 20:
                    p.kill(); p.wait()
                    return ('timeout', b'', b'', ())
    out, err = open(po, 'rb').read(), open(pe, 'rb').read()
    r = subprocess.CompletedProcess(args, p.returncode, out, err)
    w = tuple(open(os.path.join(tmp, f), 'rb').read() if os.path.exists(os.path.join(tmp, f)) else None for f in ('w1', 'w2'))
    return (r.returncode, r.stdout, r.stderr, w)

open(os.path.join(tmp, 'r1'), 'wb').write(b'R1 line\nR1 no newline')
rnd_stdin = [False]
bad = same = reject = refused = hit = gtimeout = 0
for i in range(n):
    args, files = re_case() if mode == 're' else run_case() if mode == 'run' else grow_case() if mode == 'grow' else look_case() if mode == 'look' else far_case() if mode == 'far' else cmd_case()
    rnd_stdin[0] = rnd.random() < 0.5
    if os.environ.get('FUZZ_TRACE'): open(os.environ['FUZZ_TRACE'], 'w').write(repr((i, args, files)))
    a = run(gsed, args, files)
    b = run(sedes, args, files)
    if a[0] == 'timeout':
        gtimeout += 1
        continue
    if b[0] == 'timeout':
        bad += 1; print('DIFF (sedes: time or memory)', args, files)
        continue
    if b[2].startswith(b'sedes: refused'):
        refused += 1
        if b[1]: bad += 1; print('DIFF (output before refusal)', args, files)
        continue
    g_rejects = a[0] in (1, 4) and a[1] == b'' and (b'-e expression' in a[2] or b'unknown' in a[2] or b'file ' in a[2] or b"can't find label" in a[2] or a[0] == 4)
    if g_rejects and b[0] == 1 and b[1] == b'' and b'script error' in b[2]:
        reject += 1
        continue
    if (a[0], a[1], a[3]) != (b[0], b[1], b[3]):
        bad += 1
        if bad <= 15:
            print('DIFF', args, files, '\n  gnu:', a, '\n  our:', b)
    else:
        same += 1; hit += bool(a[1].strip(b'\n\0'))
print('%s seed %d: cases %d, same %d (with output %d), both reject %d, sedes refuses %d, gnu timeout %d, DIFF %d' % (mode, seed, n, same, hit, reject, refused, gtimeout, bad))
sys.exit(1 if bad else 0)
