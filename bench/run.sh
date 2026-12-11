#!/bin/sh
# Generic microbenchmarks: sedes against GNU sed, nothing from any one script.
#   bench/run.sh [SEDES] [GSED]
# Prints instructions (G) and wall for both; every output is compared.
S=${1:-$(dirname "$0")/../target/release/sedes}; G=${2:-/opt/homebrew/bin/gsed}
T=${TMPDIR:-/tmp}/sedes-bench.$$; mkdir -p "$T"; trap 'rm -rf "$T"' EXIT
export LC_ALL=C
# 200k lines of mixed text, ~12 MB
awk 'BEGIN{srand(7); for(i=0;i<200000;i++){s=""; n=5+int(rand()*10); for(j=0;j<n;j++){w=""; l=1+int(rand()*9); for(k=0;k<l;k++) w=w sprintf("%c",97+int(rand()*26)); s=s w ((rand()<0.1)?", ":" ")}; print i ": " s "end"}}' > "$T/in"
IN="$T/in"
one() { # name, then the sed arguments
  name=$1; shift
  /usr/bin/time -l "$G" "$@" "$IN" > "$T/g.out" 2> "$T/g.t"
  /usr/bin/time -l "$S" "$@" "$IN" > "$T/s.out" 2> "$T/s.t"
  if cmp -s "$T/g.out" "$T/s.out"; then ok=same; else ok=DIFFERENT; fi
  gi=$(awk '/instructions retired/{printf "%.2f", $1/1e9}' "$T/g.t"); si=$(awk '/instructions retired/{printf "%.2f", $1/1e9}' "$T/s.t")
  gw=$(awk '/real/{print $1}' "$T/g.t"); sw=$(awk '/real/{print $1}' "$T/s.t")
  printf '%-28s gnu %7s G %6s s   sedes %7s G %6s s   x%s  %s\n' "$name" "$gi" "$gw" "$si" "$sw" "$(echo "$gi $si" | awk '{printf "%.1f", $1/$2}')" "$ok"
}
one "copy (p;d)"            -n 'p'
one "literal s"             's/end/END/'
one "s///g class"           's/[aeiou]/_/g'
one "anchored s"            's/^[0-9]*: //'
one "groups"                -E 's/^([0-9]+): ([a-z]+) ([a-z]+)/\3 \2 \1/'
one "alternation of words"  -E 's/\b(the|and|end|for|with)\b/<&>/g'
one "back-reference"        -E 's/([a-z])\1/<&>/g'
one "back-reference, a word" -E 's/([a-z]+) \1/<&>/g'
one "address regex, rare"   -n '/zzz/p'
one "address regex, .*"     -n '/a.*b.*c.*d/p'
one "hold space join"       -n 'H;${x;s/\n/,/g;p}'
one "N;P;D window"          '$!N;/^\(.*\)\n\1$/!P;D'
one "loop t"                ':a;s/^\([0-9]*\)\([0-9]\)\([0-9]\{3\}\)/\1\2,\3/;ta'
one "y"                     'y/abcdefghij/ABCDEFGHIJ/'
one "delete the tail"        's/, .*//'
one "unanchored span"       's/[a-z]*end$/X/'
one "many commands"         -e 's/a/b/;s/c/d/;s/e/f/;s/g/h/;s/i/j/;s/k/l/;s/m/n/;s/o/p/;s/q/r/;s/s/t/'
# 20k lines of 8 fields of 20 to 400 letters between semicolons, ~34 MB:
# what a state that stays on most bytes costs
awk 'BEGIN{srand(11); for(i=0;i<20000;i++){s=""; for(j=0;j<8;j++){l=20+int(rand()*380); w=""; for(k=0;k<l;k+=10) w=w substr("abcdefghijklmnopqrstuvwxyzabcdefghi", 1+int(rand()*26), 10); s=s w ";"}; print s}}' > "$T/long"
IN="$T/long"
one "long fields: swap two"   -E 's/^([^;]*);([^;]*);/\2;\1;/'
one "long fields: the third"  -n 's/^[^;]*;[^;]*;\([^;]*\);.*/\1/p'
one "long fields: search"     -n '/;[^;]*zab[^;]*;[^;]*$/p'
one "long fields: s///g"      's/;[a-z]*/|/g'
# a regex that is one sequence of bytes, sets and repetitions of a set: anchored with groups, and greedy to `$`
one "long fields: three groups" 's/^\([^;]*\);\([^;]*\);\([^;]*\);.*$/\3|\1|\2/'
one "long fields: the last two" 's/^\(.*\);\([^;]*\);\(.*\)$/\2/'
# 4k lines of 200 to 400 records `{k text}` of six kinds, ~6 MB: `s///g` with a match every few bytes
awk 'BEGIN{srand(5); for(i=0;i<4000;i++){s=""; n=200+int(rand()*200); for(j=0;j<n;j++){r=rand(); k=substr("vxTtab",1+int(rand()*6),1); w=""; l=int(rand()*24); for(q=0;q<l;q++) w=w sprintf("%c",97+int(rand()*26)); s=s "{" k " " w "}" ((r<0.05)?"; ":"")}; print s}}' > "$T/recs"
IN="$T/recs"
one "records: s///g"          's/{[vxT] [^}]*}//g'
one "records: s///g, groups"  's/{\([vxT]\) \([^}]*\)}/\2=\1;/g'
