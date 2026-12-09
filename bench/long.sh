#!/bin/sh
# A generic long run: one process, a script of 600 guarded rules that
# rewrite a tagged line step by step (a tag picks the rule, the rule
# rewrites the line and gives it the next tag, 60 steps a line), with
# groups, back-references, the hold space and a look-up in appended text.
# Nothing of any one user's script.  Prints instructions and wall for
# both seds and compares the outputs.
#   bench/long.sh [SEDES] [GSED]     (GSED=- : sedes alone)
S=${1:-$(dirname "$0")/../target/release/sedes}; G=${2:-/opt/homebrew/bin/gsed}
T=${TMPDIR:-/tmp}/sedes-long.$$; mkdir -p "$T"; [ -n "$KEEP" ] && T=$KEEP && mkdir -p "$T" || trap 'rm -rf "$T"' EXIT
export LC_ALL=C
awk 'BEGIN{
  print "/^{/{"; print "H"; print "d"; print "}"; print ":top";
  for(i=0;i<600;i++){
    n=i+1; t="~k" i "|"; u="~k" n "|"; if(i%60==59) u="~done|";
    m=i%6;
    if(m==0) printf "/^%s/{\ns/^%s\\([^ ]*\\) \\([^;]*\\);/%s\\2 \\1;/\ns/^%s/%s/\nb top\n}\n", t, t, u, t, u;
    else if(m==1) printf "/^%s/{\ns/[aeiou]\\([^aeiou ]\\)/\\1%d/\ns/^%s/%s/\nb top\n}\n", t, i%10, t, u;
    else if(m==2) printf "/^%s/{\ns/\\([a-j]\\)\\1/\\1/\ns/^%s/%s/\nb top\n}\n", t, t, u;
    else if(m==3) printf "/^%s/{\ns/^%s\\(.*\\)/\\1\\n%s\\1/\ns/^\\([^\\n]*\\)\\n%s.*/%s\\1/\nb top\n}\n", t, t, t, t, u;
    else if(m==4) printf "/^%s/{\ns/ \\([a-j]*\\) \\([a-j]*\\);/ \\2 \\1;/\nt x%d\n:x%d\ns/^%s/%s/\nb top\n}\n", t, i, i, t, u;
    else printf "/^%s/{\nG\ns/^%s\\([a-j]\\)\\([^;]*;\\)\\n.*{v \\1|\\([^}]*\\)}.*/%s\\3\\2/\ns/\\n.*//\ns/^%s/%s/\nb top\n}\n", t, t, u, t, u;
  }
  print "s/^~done|//" }' > "$T/script"
awk 'BEGIN{srand(11);
  for(c=97;c<107;c++) printf "{v %c|%c%c%c}\n", c, c+1, c, c;
  for(i=0;i<20000;i++){ s="~k" (60*int(rand()*10)) "|"; n=4+int(rand()*8);
    for(j=0;j<n;j++){ w=""; l=1+int(rand()*7); for(k=0;k<l;k++) w=w sprintf("%c",97+int(rand()*10)); s=s w (j<n-1?" ":""); }
    print s ";" } }' > "$T/in"
/usr/bin/time -l "$S" -f "$T/script" "$T/in" > "$T/s.out" 2> "$T/s.t"
si=$(awk '/instructions retired/{printf "%.2f", $1/1e9}' "$T/s.t"); sw=$(awk '/ real/{print $1}' "$T/s.t")
if [ "$G" = - ]; then echo "long run   sedes $si G $sw s"; exit 0; fi
/usr/bin/time -l "$G" -f "$T/script" "$T/in" > "$T/g.out" 2> "$T/g.t"
gi=$(awk '/instructions retired/{printf "%.2f", $1/1e9}' "$T/g.t"); gw=$(awk '/ real/{print $1}' "$T/g.t")
if cmp -s "$T/g.out" "$T/s.out"; then ok=same; else ok=DIFFERENT; fi
echo "long run   gnu $gi G $gw s   sedes $si G $sw s   $ok"
