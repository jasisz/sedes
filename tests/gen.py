#!/usr/bin/env python3
"""Writes tests/cases.txt: the cases below with what GNU sed 4.10 answers (C locale).
usage: gen.py [GSED]      (cargo test then needs no GNU sed)"""
import subprocess, sys, os
gsed = sys.argv[1] if len(sys.argv) > 1 else '/opt/homebrew/bin/gsed'
T = "one\ntwo words\nthree  spaces here\n\nfive a.b.c\nSix UPPER\nlast"
N = "a\nb\nc\nd\ne\nf\ng\nh\n"
W = "".join(l + "\n" for l in ["the same line of forty bytes and some more to it"] * 2 + ["another line that is long enough for a search, once", "short", "short",
    "a line with, commas, and a tail that goes on and on and on", "a line with, commas, and a tail that goes on and on and on", "a line with, commas, and a tail that goes on and on and oN", "last"])
R = "{v a|first}\n{v -b|second one}\n{v --ab|third}\n{v ab-|}\n{v |empty key}\n" + "{v zz|filler filler filler filler}\n" * 6 + "ab q\nb\n-b x y -b\na b a\n\nzz filler\n"
L = "end\nxend\nthe end\nen\nd\nan end of it, and the end\nendendend\nabcdefgh\nabcdefghi\nxabcdefghijx\nabcdefg\n\nabcdefghabcdefghi\n"
Z = "".join(l + "\n" for i in range(60) for l in [["ab-ab", "ab-ac", "aabaa", "aabbba", "xxyxx", "xxyyxxyy", "q", "", "aa", "abcabc-abcabc and more", "zz-zz", "xyx"][(i * 7 + i // 5) % 12]] * (1 + i % 3))
M = "".join("-%d-%d-7-%d |" % (i, 99 - i, i * 3) + " rest " + "".join("{v -%d=e%d -%d }" % (j, j, (j * 5) % 40) for j in range(0, 60, 1 + i % 4)) + "\n" for i in range(12))
C = [
 # captures: the gnulib model (DESIGN.md section 2)
 (['-E', r's/^((a|aa)){1,2}$/[\1|\2]/'], "aaa\n"),
 (['-E', r's/^((a|aa)){1,3}$/[\1|\2]/'], "aaa\n"),
 (['-E', r's/^((a)?b)*$/[\1|\2]/'], "abb\n"),
 (['-E', r's/(a*)(ab)*(b*)/[\1|\2|\3]/'], "aabb\nabab\n"),
 (['-E', r's/(a|ab)(c|bcd)(d*)/[\1|\2|\3]/'], "abcd\n"),
 (['-E', r's/(a*)+/[\1]/'], "aaa\nb\n"),
 (['-E', r's/((a)|(b))*/[\1|\2|\3]/'], "ab\nba\n"),
 # an empty left alternative is tried last (gnulib sorts the two ways by node number)
 (['-E', r's/^(|a)(a*)$/<\1|\2>/'], "aa\n"), (['-E', r's/^(|aa|a)(a*)b$/<\1|\2>/'], "aab\n"),
 (['-E', r's/^(a||aa)(a*)b$/<\1|\2>/'], "aab\n"), ([r's/\(.\(\|\w\)\)\{3\}/<&|\1|\2>/'], "aa __.\n"),
 (['-E', r's/x*|y/<&>/g'], "xyz\n"),
 ([r's/x*\|y/<&>/g'], "xyz\n"),
 ([r's/\(a\)\(b\)\?/[\1|\2]/g'], "abaab\n"),
 ([r's/a\{2,3\}/X/g'], "a aa aaa aaaa aaaaa\n"),
 (['-E', r's/a{,2}b{1,}/X/g'], "b ab aab aaab\n"),
 # several ends: gnulib reads the groups off the paths to the end reached without an assertion
 # (`.$|(a)` on "ca" gives the group the a): groups refused, the span given
 (['-E', r's/.$|(a)/<&|\1>/'], "ca\n"), (['-E', r's/.$|(a)/<&>/'], "ca\n"), (['-E', r's/(.)$|(a)$/<&|\1|\2>/'], "ca\n"),
 (['-E', r's/(.$|(a))$/<&|\1|\2>/'], "ca\n"), (['-E', r'/.$|(a)/s//<&>/'], "ca\n"),
 # one match replaced where it stands: the shorter side moves, with and without room before it
 ([r's/^one //;s/two/2222222/;s/w/WWWWWWWWWWWWWWW/;s/ds$//;s/W*/<&>/;s/2\(2*\)/\1\1\1/'], "one two words\n"),
 ([r's/^..//;s/a/bbbbbb/;s/b*/x/;s/$/yyyy/;s/^/zz/;s/x\(.*\)y/\1\1/'], "12a3456789\n"),
 ([r's/^[^;]*;//;s/\([^;]*\);\([^;]*\)/\2;\1/;s/;/;;;;;;;;;;;;;;;;;;;;;;/2;s/x*$/END/'], "aaaa;bb;cccccccccccc;d;eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee\n"),
 # back-references
 ([r's/\(.\)\1/<&>/g'], "aabbcdd abba\n"),
 (['-E', r's/(a+)b\1/X/'], "aabaa aaba\n"),
 (['-E', r'/^(.+)\1$/p', '-n'], "abab\naba\nxx\n"),
 ([r's/\(a\)\1/X/I'], "aA Aa\n"),
 # anchors, words, classes
 ([r's/\<./<&>/g'], T), ([r's/.\>/<&>/g'], T), ([r's/\b/|/g'], T), ([r's/\B/-/g'], "ab cd\n"),
 ([r's/\w\+/W/2'], T), ([r's/\W/_/g;s/\s/~/g'], T), ([r's/[[:upper:]]\+/U/g;s/[[:digit:][:punct:]]/#/g'], T),
 ([r's/[]a]/X/g;s/[^]b-d]/./g'], "a]bcde\n"), ([r's/^*a/X/'], "*a\n"), ([r's/a\{1/X/'], "a\n"),
 ([r's/a\|^b/X/g'], "ba b\n"), (['-E', r's/a|b$/X/g'], "ab b\n"),
 ([r's/A/x/Ig;s/[b-c]/y/Ig'], "aAbBcC\n"),
 (['-E', r's/a??b/X/'], "ab\n"), (['-E', r's/()/X/g'], "ab\n"), (['-E', r's/a**/X/g'], "aab\n"),
 # the M flag
 ([r'N;N;s/^/>/Mg'], N), ([r'N;N;s/$/</Mg'], N), ([r'N;s/a.b/X/'], N), ([r'N;s/a[^x]b/X/M'], N),
 ([r'N;s/\`a\n/X/'], N),
 # empty regex, special cases of s
 ([r'/two/s//2/'], T), ([r'/o/{s//0/2;s//[&]/}'], T), ([r's/o/\n/2p', '-n'], T), ([r's/ /\t|\&|\//g'], T),
 ([r's/\(o\)/\1\1/3g'], "oooooo\n"), ([r's/x*/-/g'], "abc\n"), ([r's/b*/-/2'], "abc\n"),
 ([r's|a\|b|X|g'], "a|b ab\n"), ([r's,a\,b,X,'], "a,b\n"), ([r's/a/b\
c/'], "a\n"),
 (['-n', r's/e/E/w /dev/stdout'], T), ([r's/e/E/gw /dev/stdout'], T),
 # addresses
 (['-n', '2,4p'], N), (['-n', '2,+2p'], N), (['-n', '2,~4p'], N), (['-n', '1~3p'], N), (['-n', '0~3p'], N),
 (['-n', '$p'], T), (['-n', '/b/,/d/p'], N), (['-n', '/b/,/b/p'], N), (['-n', '0,/a/p'], N), (['-n', '1,/a/p'], N),
 (['-n', '4,2p'], N), (['-n', '/c/,2p'], N), (['-n', '2!p'], N), (['-n', '2,4!p'], N), (['-n', r'\,a,p'], N),
 (['-n', '/A/Ip'], N), (['-n', '/b/,+1{/c/!p}'], N), (['-n', '2,4{=;p}'], N),
 # commands
 (['N;P;D'], N), (['$!N;s/\\n/+/'], N), (['-n', 'H;${x;s/\\n/,/g;p}'], N), (['G'], T), (['1!G;h;$!d'], N),
 (['-n', 'x;p'], T), (['y/abc/xyz/'], N), ([r'y/a\nb/b a/;N'], N), ([r'y,a\,,b;,'], "a,\n"),
 (['2q'], N), (['2q5'], N), (['2Q'], N), (['3Q7'], N), (['-n', '$='], T), (['='], T),
 (['2a hello', '-e', '3i\\', '-e', 'world'], N), (['2c\\\nchanged\\\ntwice'], N), (['2,4c text'], N), (['$!{2,4c text\n}'], N),
 (['a\\  keep'], "x\n"), (['1a\\\n  lead\\\n  more'], "x\ny\n"), (['2d;4D'], N), (['n;d'], N), (['$!N;$!N;l'], N),
 (['l'], "a\tb\\c\x01\x7f\xff " + "x" * 100 + "\n"), (['l 20'], "x" * 50 + "\n"), (['-l', '10', 'l'], "x" * 30 + "\n"), (['l 1'], "abc\n"), (['l 0'], "x" * 100 + "\n"),
 (['-n', ':a;s/^a/b/;ta;p'], "aaa\n"), ([':a;s/^\\(x*\\)a/\\1x/;ta'], "aaab\n"), (['s/a/b/;T;s/$/!/'], "a\nc\n"),
 (['-n', '/b/{p;b};s/^/-/p'], N), (['b e;d;:e'], N), (['2{N;N;s/\\n/ /g}'], N), (['z;s/^$/empty/'], N),
 (['-n', '2{p;p}'], N), (['2{h;d};${G}'], N), (['-s', '-n', '$p;1p'], N), (['2{x;p;x}'], N), (['F'], "x\n"),
 (['2r /dev/null'], N), (['w /dev/stdout'], "a\nb"), (['-n', '/a/w /dev/stdout\n/b/w /dev/stdout'], N),
 (['#n\np'], N), (['-e', '#n', '-e', 'p'], N), (['-n', '-e', 'p;p'], "a"), (['$!d'], "a\nb"), (['G'], "a"), (['N'], "a\nb\nc\n"), (['$!N;P;D'], "a\nb\nc"),
 (['--posix', 'p'], "a\n"), (['s/a/\\U&/'], "a\n"), (['e'], "a\n"), (['s/\\x41/b/'], "A\n"),
 (['-z', 's/\\n/,/g'], "a\nb\0c\nd\0"), (['-z', '$!N;l'], "a\0b\0c"), (['-E', '-n', 's/(a)|b/\\1/p'], N),
 (['-n', '--expression=p'], "x\n"), (['--quiet', 'p'], "x\n"), (['-n', '/x/{p', '-e', 'p}'], "x\n"),
 # the backtracker: the ways out of a long run by a search for the byte that follows, the registers put back
 # one at a time, a text that must stand behind a second loop
 ([r'$!N;/^\(.*\)\n\1$/!P;D'], W), ([r'$!N;/^\(.*\)\n\1$/!P;D'], W.replace("\n", "\n\n")), (['-n', r'$!N;/^\(.*\)\n.*\1$/p;D'], W),
 ([r's/^\(a*\)\(b*\)\(a*\)c\1\3/[\1|\2|\3]/'], "aabbaacaaaa\nabacaa\nbbc\naabaacaaa\n"),
 (['/^{/{\nH\nd\n}\nG\ns/^\\(.*\\)\\n\\(.*\\n\\)*{v -*\\1|/<\\1>/'], R),
 (['/^{/{\nH\nd\n}\nG\n/^\\(.*\\) \\(\\(.*\\) \\)*\\1\\n/P\ns/^\\(.*\\)\\n\\(.*\\n\\)*{v -*\\1|\\(.*\\)}/<\\1=\\3>/'], R),
 (['/^{/{\nH\nd\n}\nG\ns/^\\([ab-]*\\) \\(.*\\n\\)*{v -*\\1|\\([^}]*\\)}/<\\1=\\3>/'], R),
 # a regex that is nothing but a text (its place is the match), texts of one byte to more than eight, at the end
 # of a buffer and of a short one
 (['s/end/END/'], L), (['s/end/<&>/g'], L), (['-n', '/end/p'], L), (['s/end/X/2'], L), (['-n', 's/d/[&]/gp'], L),
 (['s/abcdefg/7/;s/abcdefgh/8/'], L), (['s/abcdefghi/9/g'], L), (['-n', '/abcdefghij/p;/efgh$/p'], L), (['s/en*d/<&>/g;s/\\(end\\)/[\\1]/'], L),
 (['$!N;s/end\\nx/|/;P;D'], L), (['-E', 's/end|end/2/g;s/abcdefgh(i|)/<&>/'], L), (['s/END/x/Ig'], L),
 # a regex with a back-reference that can only match at the start of the buffer: its twin is asked or not as its
 # answers were of use, over runs of lines that match and that do not
 (['-n', '/^\\([a-z]*\\)-\\1$/p'], Z), (['s/^\\(a*\\)b*\\1$/<\\1>/'], Z), (['-n', '/^\\(.*\\)-\\1/p;/^\\(.\\)\\1/p'], Z),
 ([':m\ns/^[^-|]*//\nt n\n:n\n/^|/b\ns/^-\\([0-9][0-9]*\\)\\([^0-9][^|]*|\\)\\(.*\\){v -\\1=\\([^}]*\\)}/\\4 \\2a\\3{K -\\1=\\4}/\nt m\ns/^-\\([^|]*|\\)/\\1a/\nt m'], M),
 (['-E', '-n', 's/^(x+)(y*)\\1\\2?$/[\\1,\\2]/p'], Z), (['$!N;/^\\(.*\\)\\n\\1$/!P;D'], Z),
 # errors
 (['s/a/b'], "a\n"), (['s/\\(a/b/'], "a\n"), (['-E', 's/a{2,1}/b/'], "a\n"), (['b nowhere'], "a\n"), (['}'], "a\n"), (['{p'], "a\n"),
 (['s/a/\\1/'], "a\n"), (['y/ab/c/'], "a\n"), (['3,1!'], "a\n"), (['k'], "a\n"), (['s/a/b/gg'], "a\n"), (['s/a/b/0'], "a\n"), (['0p'], "a\n"), (['p;p x'], "a\n"),
]
def hx(b): return b.hex() if b else '-'
out = []
for args, inp in C:
    inp = inp.encode('latin-1')
    p = subprocess.run([gsed] + args, input=inp, capture_output=True, env={'LC_ALL': 'C', 'PATH': os.environ['PATH']})
    out.append('\n'.join(['A ' + hx(a.encode('latin-1')) for a in args] + ['I ' + hx(inp), 'R %d' % p.returncode, 'O ' + hx(p.stdout), '# ' + ' '.join(repr(a) for a in args)]))
open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'cases.txt'), 'w').write('\n\n'.join(out) + '\n')
print(len(out), 'cases')
