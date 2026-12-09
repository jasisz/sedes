#!/bin/sh
# Run GNU sed's own testsuite (a copy of the 4.10 sources' testsuite/) against
# a sed binary:   run.sh NAME /path/to/sed
# Each test runs in work.NAME/ with ./sed/sed being a wrapper that notes when
# the binary refuses a script.  Result per test in out.NAME: pass, skip, fail,
# refused (failed, and the binary refused at least one script in it).
name=$1; bin=$2
src=${GSED_SRC:?set GSED_SRC to an unpacked GNU sed 4.10 source tree}
here=$(cd "$(dirname "$0")" && pwd)
w=$here/work.$name
rm -rf "$w"; mkdir -p "$w/sed" "$w/real" "$w/log"
ln -s "$bin" "$w/real/sed"
cp -R "$src/testsuite" "$w/testsuite"
cp "$src/init.cfg" "$w/" 2>/dev/null
cat > "$w/sed/sed" <<EOW
#!/bin/sh
# (the suite's own plumbing edits files in place, init.cfg: served by GNU sed, it is not under test)
if [ "\$1" = -i ] && [ "\$2" = -e ] && [ "\$3" = 's/\\r//g' ]; then exec /opt/homebrew/bin/gsed "\$@"; fi
if [ "\$1" = -i ] && [ "\$2" = '/warning: failed to set default file creation context/d' ]; then exec /opt/homebrew/bin/gsed "\$@"; fi
e=\$(mktemp)
PATH="$w/real:\$PATH" sed "\$@" 2> "\$e"; rc=\$?
if grep -q '^sedes: refused' "\$e"; then grep '^sedes: refused' "\$e" >> "$w/refused.now"; fi
cat "\$e" >&2; rm -f "\$e"
exit \$rc
EOW
chmod +x "$w/sed/sed"
cd "$w" || exit 1
: > "$here/out.$name"
for t in testsuite/*.sh testsuite/misc.pl; do
  b=$(basename "$t")
  rm -f refused.now
  if [ "$b" = misc.pl ]; then
    (PATH="$w/sed:$PATH" LC_ALL=C srcdir=. abs_top_srcdir="$src" VERSION=4.10 GUARD_GB=2 GUARD_SECS=300 nice -n 19 "$HOME/PycharmProjects/kompost/bin/guard" perl -I testsuite -Mstrict -MCoreutils -MCuSkip testsuite/misc.pl) > "log/$b.log" 2>&1 9>&2
  else
    (LC_ALL=C srcdir=. abs_top_srcdir="$src" abs_top_builddir="$w" VERSION=4.10 AWK=awk built_programs=sed GUARD_GB=2 GUARD_SECS=120 nice -n 19 "$HOME/PycharmProjects/kompost/bin/guard" sh "$t") > "log/$b.log" 2>&1 9>&2
  fi
  rc=$?
  case $rc in
    0) r=pass ;;
    77) r=skip ;;
    *) if [ -s refused.now ]; then r="refused($(sort -u refused.now | sed 's/sedes: refused: //' | tr '\n' ';'))"; else r=fail; fi ;;
  esac
  echo "$b $r" >> "$here/out.$name"
done
cut -d' ' -f2 "$here/out.$name" | cut -d'(' -f1 | sort | uniq -c
