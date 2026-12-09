#!/bin/sh
# Many similar commands: 100 substitutions that share their literal start
# and differ in a text further on (`s/<k \([0-9]*NN\);/\1;/g`), on 3,000
# lines of 20 to 100 records.  Two inputs: every ending occurs; five
# endings only (95 commands never match).  Nothing of any one user's
# script.  Prints instructions and wall for both seds and compares.
#   bench/inner.sh [SEDES] [GSED]     (GSED=- : sedes alone)
S=${1:-$(dirname "$0")/../target/release/sedes}; G=${2:-/opt/homebrew/bin/gsed}
T=${TMPDIR:-/tmp}/sedes-inner.$$; mkdir -p "$T"; trap 'rm -rf "$T"' EXIT
export LC_ALL=C
awk 'BEGIN{for(i=0;i<100;i++) printf "s/<k \\([0-9]*%02d\\);/\\1;/g\n", i}' > "$T/script"
awk 'BEGIN{srand(5); for(l=0;l<3000;l++){s=""; n=20+int(rand()*80); for(j=0;j<n;j++) s=s "<k " int(rand()*1000000) "; w" j%7 " "; print s}}' > "$T/all"
awk 'BEGIN{srand(6); for(l=0;l<3000;l++){s=""; n=20+int(rand()*80); for(j=0;j<n;j++) s=s "<k " 100+int(rand()*5)*100+7 "; w" j%7 " "; print s}}' > "$T/five"
for f in all five; do
  /usr/bin/time -l "$S" -f "$T/script" "$T/$f" > "$T/s.out" 2> "$T/s.t"
  si=$(awk '/instructions retired/{printf "%.2f", $1/1e9}' "$T/s.t"); sw=$(awk '/ real/{print $1}' "$T/s.t")
  if [ "$G" = - ]; then echo "inner $f   sedes $si G $sw s"; continue; fi
  /usr/bin/time -l "$G" -f "$T/script" "$T/$f" > "$T/g.out" 2> "$T/g.t"
  gi=$(awk '/instructions retired/{printf "%.2f", $1/1e9}' "$T/g.t"); gw=$(awk '/ real/{print $1}' "$T/g.t")
  if cmp -s "$T/g.out" "$T/s.out"; then ok=same; else ok=DIFFERENT; fi
  echo "inner $f   gnu $gi G $gw s   sedes $si G $sw s   $ok"
done
