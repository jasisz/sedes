# sedes: design (v0.1 → v0.3)

sedes ("a sed you can sit on") is a fast sed in Rust. It exists because Sedno, a Lean kernel written
in sed, is bound by GNU sed's speed, but it is a general sed and is judged as one.

## State of sedes, 2026-12-09 night (the commit that adds section 19; binary `local-data/bin/sedes-n35`)

(Section 20, n36: a run that gives back bytes to the sets after it is a decided sequence; the Sedno declarations −3.2 to −3.7 % instructions, s8 −1.3 %, all.tasks −1.5 %; the table below is n35.)

(Section 21, n37: an address asks its own engine, and its search has no frames of its own; the Sedno declarations −4.4 to −4.9 % instructions and −0.5 to −2.0 % cycles, s8 −6.2 %, all.tasks −6.7 %, `bench/long.sh` −4.2 %; the memory of n36 was no loss.)

(Section 22, n38: `$` and a line number alone are asked in `match_address`; the rows of n37 that sat in noise settled by user-space counts and cycles; a table of byte places that mends itself after an edit measured and dropped (gross ceiling 2.7 %, the build lost); the Sedno declarations −0.7 to −1.5 % cycles, `hold space join` −2 %, a `$` address −10 % instructions.)

(Section 23, n39: memchr's cost on the Sedno kernel is its mispredicted exit (~4 % of the cycles), not the bytes it reads (1.4 % to the end of the buffer); the first 64 bytes of a search compared at once with one branch (`regex/find.rs`): the Sedno declarations −5.5 to −8 % cycles and wall, s8 −4 to −5 %; bytes known absent across edits, longer lists and every place as bits measured and dropped; the mark loop's two speeds are n38's too.)

**What it is.**  A sed in Rust, one dependency (memchr), 9,800 lines
(10,800 with tests and fuzzers).  The contract: for every invocation it accepts, stdout,
the files of `w` and the exit status are byte for byte those of GNU sed
4.10 under `LC_ALL=C`; what it cannot do exactly it refuses before reading
any input.  It knows nothing of Sedno: every optimisation is stated on sed
and regex concepts and shows on `bench/`.  Local repository, no remote.

**Numbers against GNU sed 4.10** (instructions unless said; M2, under load):

| | GNU sed | sedes | |
|---|---|---|---|
| s8 (230 Sedno cycles, 12 M regex calls) | 120.7 G, 41.7 G cycles, 13.4 s, 580 MB | 10.23 G, 3.55 G cycles, 1.02 s, 98 MB (n29: 11.45 G, 4.27 G, 1.23 s, 102 MB) | 11.8 times fewer instructions, 11.7 times cycles, 13 times wall, 5.9 times memory |
| all.tasks (1,838 cycles, 89 M calls) | 923.4 G, 317.5 G, 99.5 s, 884 MB | 68.78 G, 23.9 G, 6.9 s, 138 MB (n29: 77.95 G, 29.2 G, 8.4 s, 148 MB) | 13.4 times, 13.3 times, 14 times, 6.4 times |
| the heaviest declarations of a 1/16 of Init on Sedno f5ca9a6 (section 18) | not run | `_proof_1_3` 820 G, 78 s, 161 MB; `_proof_1_1` 1,992 G, 190 s, 163 MB | n29: 1,053 G, 101 s and 2,516 G, 243 s |
| Sedno `arena-run` of Init.Prelude, 4 processes, wall | 42.2 s | 13.3 to 13.9 s (v0.2, section 10; v0.1 19.7 s) | not measured again since: the rest of the pipeline is not sed's |
| `bench/run.sh`, 25 rows | | | 2.8 times (a word twice: 18.6 G against 6.7 G) to 548 times (`long fields: the last two`, a greedy sequence), median 6.8 times; records under `s///g` 8.9 and 25.8 times (section 18); the back-reference row 14.2 G against 0.56 G, 25 times (section 17; 2.6 times before); `N;P;D` with a back-reference 12.91 G against 0.37 G |
| `bench/long.sh` (600 guarded rules, 1.2 M steps) | 275.7 G, 32 s | 11.56 G, 0.9 s | 23.9 times |
| `bench/inner.sh` (100 commands with one literal start) | 8.40 G / 2.70 G | 0.60 G / 0.35 G | 14 times / 7.7 times |
| look-up in a megabyte of hold space, 2,000 look-ups | 177 ms a look-up (353 s), 13 MB | 55 µs a look-up, 1.285 G, 3.9 MB | 3,200 times |
| the blow-up repro (section 14), hold of 0.7 / 5.6 / 45 / 179 kB | 21.9 / 37.7 / 165.8 / 589.1 M; 2.6 to 60 MB | 19.4 / 22.4 / 49.9 / 144.0 M; 1.5 to 5.5 MB | bounded; the build before section 14 passed 2 GB |
| `fuzz/stress.py`, 523 look-up shapes with back-references | 62.4 G | 13.1 G; the worst single case 2.7 times GNU | section 15 (n26) |
| back-references after `G;G;x` that blew up (`tests/slow/`, section 19) | `seq42` 25.4 G, 2.2 s; `look` 11.2 G, 0.76 s, 127 MB | 57 M; 3.48 G, 0.26 s, 16 MB (n30: 487 G, 27 s; no end in 5 min) | `fuzz/slowref.py` on a fresh seed: worst 2.2 times GNU (n30: 12 times) |
| Sedno's mark loop on a saved pattern space of 3.2 MB, 278 names | 301.8 G, 61.2 G cycles, 18.7 s, 1,720 MB | 0.95 G, 0.17 G cycles, 0.05 s, 13.4 MB | 320 times; section 16 |

Both md5s are as required: s8 `58105507c47aa01226ebf655fbfceef5`,
all.tasks `4c9efbcff401fdb2f9b56e4cb919b09b`.

**What is refused** (exit 1, `sedes: refused: ...`, nothing printed):

- commands and options: `e` and `s///e`, `R`, `v VERSION`, `-i`, `-b`,
  `--posix`, `--debug`, `--sandbox`, `--follow-symlinks`, `r` and `w` on
  `/dev/stdin`, `M` together with `-z`, text of `a i c` that ends the
  script in a backslash;
- escapes: `\d \o \x \c` in a regex or a replacement, `\L \U \l \u \E`;
  collating elements of more than one character; any locale but C;
- regexes whose GNU answer is an accident of gnulib that no rule here
  gives (sections 2.3, 2.4, 8): groups read from a regex in which a
  repetition can match the empty string or meets a word assertion, or
  that can end both past an assertion and without one; a back-reference
  to a group inside a repetition, or to one that a path can go round, or
  beside a repetition that can match the empty string; `^` after or `$`
  before something that matches text (without `M`); `\B` in a regex with
  an unbounded repetition; a regex too big.
- In the fuzzers: 11 % of random regexes refused (`re`), 10 % of `run`,
  8 % of `grow`, under 1 % of `look`, none of `cmd`.  Sedno's scripts:
  none.

**Fuzzing.**  Against GNU sed, every case one script and one input,
stdout and exit status compared; a timeout of sedes alone counts as a
difference.  In the logs kept: 1.38 M cases (`re` 760 k, `cmd` 264 k, `run`
120 k, `grow` 77 k, `look` 48 k, `leave` 61 k, `twice` 54 k; of them the debug build
with its self-checks an eighth), plus `fuzz/stress.py` (2,750 cases).  The rounds of today
(sections 13 to 17) ended with DIFF 0 on fresh seeds each; the 27
differences in the older logs are the ones sections 8, 11 and 14 tell of,
each fixed or turned into a refusal.  GNU's own test suite: the harness
is in `gnu-suite/`.  `cargo test`: 243 cases with GNU's answers written
down, release and debug.  The gate of a step: both of these, the five
modes on fresh seeds (`re` 20 k, `cmd` 15 k, `run` 8 k, `grow` 6 k, `look`
4 k; `local-data/gate2.sh`), both md5s, `bench/`.

**Open.**

1. (closed in section 16: the literal rows are under the build of
   section 12, a regex that is only text 11 % under.)
2. A search that needs the backtracker's memory pays for the steps made
   without it: the worst stress case is 2.7 times GNU (section 15).
3. `G` without a copy (40 % of a look-up in a megabyte; section 14).
4. (closed in section 18: a regex that is one sequence is matched
   without the automaton, and `s///g` goes through its matches in one
   loop; the heaviest declarations 21 to 22 % under.)
5. The heavy Init declaration (section 15) is Sedno's to shorten more
   than sedes': with the kernel of
   Sedno 853c6cc it is accepted in 3,334 G instructions, 4.5 minutes and
   171 MB (n26: 5,227 G; n18: 5,642 G; section 16); with the kernel
   before, no verdict in 20 minutes on n18 and n24.
6. `R`, `\x` and the case conversions are refused though nothing in
   gnulib makes them hard: no user has asked.
7. The sampler does not attach on this machine since this morning.
8. A back-reference to a group of any length pays a search at every
   start of its twin: `([a-z]+) \1` is 2.8 times GNU sed (section 17).
9. Whether an anchored regex asks its twin is still section 16's rule,
   which only ever asks more; measuring both ways lost 0.1 % on the
   heaviest declarations for want of what a twin's call costs (section 17).
10. A sequence at the break-even of its rule pays for waiting (+1.8 %
   on one row), and the balance of a sequence is kept whole, so a
   change of regime costs what was won before (section 18).

## 0. The contract

1. **It is a sed.** For every invocation sedes accepts (options + script + input), stdout, the files
   written by `w`, and the exit status are byte-identical to GNU sed 4.10 run with `LC_ALL=C`.
   What sedes cannot do exactly it refuses at parse time: exit status 1, message
   `sedes: refused: <feature>` on stderr, nothing on stdout, before any input is read.
   There is no "approximately". Texts of error messages (stderr) are not part of the contract.
   A script GNU sed rejects must be rejected by sedes too.
2. **It knows nothing about Sedno.** No script-specific code, no recognition of rule shapes. Every
   optimisation is stated on sed/regex concepts and must show on generic microbenchmarks
   (`bench/`), which are part of the repository.
3. **Sedno is not changed for it.** Sedno keeps giving the same verdicts on GNU and BSD sed.
   sedes is an optional `SED=`.

The reference is the binary `/opt/homebrew/bin/gsed` (4.10, bundled gnulib regex + dfa.c) and the
4.10 sources. Where POSIX and GNU differ, GNU wins.

## 1. Command subset of v0.1

Survey (the scripts of sedno-v2: kernel*.sed, the dispatch pipeline, sedno, sedno-export, tests;
generated `kernelf` of init-prelude, 102,898 lines): commands `s` (flags `g`, `p`, none),
`b t : { } ! x h H g G y D N n p d q = r #`, addresses: regex (BRE), line number, `$`, `addr1,addr2`
(numbers, regex, `$`), empty regex `//` (address and `s//…/`), GNU flag `M` on addresses (gnum.sed,
only when `--version` says GNU sed, which sedes does not say), options `-n -e -f -u`. Regex: BRE
only; brackets incl. negated; `*`; `\{n\}`; groups; `\n`; `^ $`; 31 rules with a backreference inside
the regex (always to a group outside any repetition); no `\| \+ \? \< \> \b \w` and no classes.

**Accepted in v0.1**

- Options: `-n`, `-e`, `-f`, `-E`/`-r`, `-s`, `-u`, `-z`, `-l N`, `--expression/--file/--quiet/--silent/
  --regexp-extended/--separate/--unbuffered/--null-data/--line-length`; `--version` and `--help` (the one stated exception to byte identity: they name sedes, and deliberately do not contain the words "GNU sed", so scripts that probe for GNU get "no");
  script as first operand; files, `-` = stdin.
- Addresses: `N`, `$`, `/re/`, `\cREc`, flags `I` and `M`, `first~step`, `addr1,addr2`, `addr1,+N`,
  `addr1,~N`, `0,/re/`, `!` (with GNU's tolerance for spaces and multiple `!` as GNU has it).
- Commands: `{ } = a i c b t T d D g G h H l n N p P q Q r s w W x y z # :label F`.
  `a i c` in the one-liner GNU form and the POSIX `a\`+newline form. `q`/`Q` with exit code.
  `s` flags: `g`, `p`, `N`, `i`/`I`, `m`/`M`, `w file`, and combinations. `w` to `/dev/stdout`,
  `/dev/stderr`. Replacement: `&`, `\&`, `\1`..`\9`, `\n`, escaped newline, `\t \f \v \a \r`.
- Regex: POSIX BRE and ERE as GNU reads them: `\( \) \{ \} \| \+ \?` (BRE), `( ) { } | + ?` (ERE),
  `*`, `.`, brackets with ranges, classes `[:alpha:]` etc., single-character `[.x.]`/`[=x=]`,
  anchors `^ $` (context rules of GNU BRE), `` \` `` `\'`, `\< \> \b \B`, `\w \W \s \S`,
  backreferences `\1`..`\9` (restricted, §2.4), text escapes `\n \t \f \v \a \r`, `\` + delimiter.

**Refused in v0.1** (parse time, loudly)

- `e` command and `s///e`; `-i`/`--in-place`; `--posix`; `--debug`; `--sandbox`; `--follow-symlinks`;
  `-b`; `R` (cheap, but a second input stream: v0.2); bare `v` is accepted as a no-op; `v VERSION` is refused.
- `\d \o \x \c` escapes in regex and replacement (GNU's rules on what the produced character means
  are irregular); `\L \U \l \u \E` in the replacement.
- Multi-character collating elements/equivalence classes; `M` together with `-z`.
- Regex shapes whose GNU answer is an artifact of gnulib we do not model (§2.3, §2.4): captures
  wanted from a repetition whose body can match empty; backreferences outside the safe class.
- Any locale other than C: sedes behaves as `LC_ALL=C` whatever the environment says (documented;
  bytes are characters). This is the one place where "same invocation" means "with LC_ALL=C".

## 2. Regex semantics: one own engine, modelled on what gnulib does (Option 2, but not POSIX)

### 2.1 What GNU sed really computes

GNU sed's matches come from gnulib `regexec.c` (dfa.c is only a filter that says "no match" early).
It is **not** POSIX-submatch-correct, so an Okui–Suzuki/Laurikari POSIX engine would be *wrong* for
our contract. From the 4.10 sources (`re_search_internal`, `check_matching`, `sift_states_backward`,
`set_regs`, `proceed_next_node`, `update_regs`):

- **start**: the leftmost position where any match starts;
- **end**: the longest match from that start (`fl_longest_match`);
- **groups**: walk the NFA from the start node over the states that survived sifting (= lie on some
  path start→end); at an epsilon fork take the lowest-numbered successor that survived. Node numbers
  are assigned in post-order (`calc_first`), so that is: left alternative first, loop body before
  loop exit. No backtracking unless the pattern has backreferences. Registers are set by
  `update_regs` (a group not passed in the last iteration of an enclosing loop keeps its old value,
  which POSIX forbids and GNU does).

So GNU's rule is: *leftmost; longest overall; among the paths over exactly that span the first in
priority (Perl) order*. Example: `\(a\|ab\)\(c\|bcd\)` on `abcd` gives `\1=a`, `\2=bcd` under both
rules, but `\(a*\)*`-like and loop-carried groups differ from POSIX. Intervals are expanded by
`parse_dup_op` into copies: `x\{1,3\}` = `x((x)?x)?` (left-nested optionals), which fixes the priority
order among iterations; sedes expands the same way into the same tree.

Regex-automata (Option 1) is rejected: its captures are leftmost-first over the whole pattern and
cannot be pinned to the longest span; using it only for "where coincidence is provable" leaves us
owning a second engine anyway, and v0.2/v0.3 need to own the DFA (multi-pattern states, transition
summaries per chunk). One engine, no regex crate. `memchr` is the only candidate dependency.

### 2.2 The engine

Bytes are characters. Pipeline: sed-level text normalisation (`\n` etc., delimiter unescaping, as
`match_slash`/`normalize_text`) → BRE/ERE parser (GNU syntax bits as sed sets them:
`RE_SYNTAX_POSIX_BASIC/EXTENDED & ~RE_DOT_NOT_NULL`, `**` allowed, `M` = `. [^x]` exclude newline and
`^ $` at lines, `I` = ASCII case folding) → AST → gnulib-shaped tree (interval expansion, `x+` = `xx*`,
`x?` = `x|ε`) → Thompson NFA with priorities and assertion edges (`^ $ \` \' \< \> \b \B`).

Three matchers over that NFA:

1. **Forward lazy DFA** (subset construction on demand, byte classes, state = sorted NFA set +
   look-behind class; assertions resolved with one byte of context each way). Gives for a start
   position the longest end. Used for: address tests (boolean), `s` without groups.
   - *Leftmost start, one pass (after Astra's finding 4; the first draft tried starts one by one,
     which is Θ(n²) on `a.*b\|c` over `aⁿc`).* The unanchored DFA keeps its NFA threads in groups
     ordered by start position, oldest first (RE2's longest-match layout): a state is a sequence of
     sets; a node already present in an older group is dropped from younger ones. When a group
     reaches the match node, all younger groups are dropped and no new start is injected. The last
     position at which a match was signalled before the state dies is the end of the
     leftmost-longest match. One forward pass; the scan stops at the dead state, not at the end of
     the buffer. The start is then found by the backward pass of (2), which costs the match span only.
   - *Anchored fast fail.* A pattern that can only start at offset 0 (`^…` without `M`, `` \` ``)
     runs the anchored DFA from 0 only; a miss stops at the first dead state, usually after 1–3 bytes.
2. **Backward DFA and group resolution.** A second lazy DFA runs over the *same* NFA with its
   edges transposed, from the end `e` towards the start. Its state at position `p` is the set of NFA
   nodes from which (match, `e`) is reachable: gnulib's sifted set, with assertions evaluated on the
   real neighbours of `p`. The smallest `p` whose set contains the start node is the start of the
   match (leftmost, since the leftmost-longest match ends at `e`). Only when the replacement or the
   regex refers to a group, the set of each position is kept (an interned id per position) and one
   forward walk from `s` follows: at each fork the first successor contained in the set of the
   current position. The walk only visits nodes reachable from the start, so the intersection with
   gnulib's forward `state_log` is implied. Linear in the span, no backtracking, registers updated
   exactly as `update_regs` does (`opt_subexp`, `prev_idx_match`). Cost: two passes over the
   *match*, not over the buffer.

   Topology (normative, from `parse_dup_op`, `lower_subexps`, `calc_first`, `link_nfa_ast`): nodes are
   numbered in post-order of the final tree, so for `ALT(l, r)` the entry of `l` is lower than the
   entry of `r`, for `ALT(l, ∅)` and `STAR(l)` the entry of `l` is lower than the continuation; the
   walk's "lowest surviving destination" is therefore "left / body first". `x\{n,m\}` is
   `x … x` (n copies) followed by `((x? x)? x)?` (m−n copies, left-nested); `x\+` is `x x*`; the group
   that is the direct operand of `*`, `?` or of an optional copy carries `opt_subexp`, and so do its
   later copies; the copy made *before* marking (the last mandatory one) does not. A group number
   occurs once per copy, and the registers hold what the last copy passed wrote.
   Normative cases (from the review, checked on gsed): `^((a|aa)){1,2}$` on `aaa` → `\1=aa \2=aa`;
   the same with `{1,3}` → `\1=a \2=a`; `^((a)?b)*$` on `abb` → `\1=b \2=a`.
   The one place where gnulib does *not* take the lowest destination is the epsilon revisit
   (`eps_via_nodes`), which needs a loop whose body matches empty: §2.3 refuses exactly that.
3. **Backtracking matcher** for patterns with backreferences (§2.4).

`s///g`, `s///N`, empty matches and the "empty match right after a match" rule follow `do_subst`
line for line; `^` after the first match follows `match_regex` (`buf_start_offset`). The empty regex
`//` is the last regex *executed* (dynamic, as in GNU), with the group count checked at run time.

### 2.3 Where gnulib's answer is an artifact: refuse

If a repetition's body can match the empty string (`\(a*\)*`, `\(a\|\)*`, `\(\)*`) gnulib escapes the
loop with `eps_via_nodes` bookkeeping whose result depends on implementation detail. The *language*
is still well defined, so such a regex is accepted where only the span is needed (addresses, `s`
without group references) and **refused when groups are needed**. The fuzzer tells us if the
refused class can shrink; nothing is guessed.

### 2.4 Backreferences

gnulib decides "is there a match and where does it end" with a loose rule (a backreference may be
compared with *any* occurrence of its group consistent with the state log) and only later walks with
real registers; when the two disagree the whole search answers "no match", even if a later start
would match. For a group that every path passes **at most once before the backreference**, loose and
exact coincide. v0.1 accepts `\k` in a regex iff: group `k` is closed before `\k`, group `k` is not
inside any repetition (`*`, `\+`, interval with max > 1), and `\k` is not inside group `k`. Everything else
with a backreference is refused. Sedno's 31 rules are all of the form `…\([0-9]*\)…\1…`.

Matching: depth-first search over the NFA from each candidate start in increasing order
(first-byte filter), paths in priority order. The answer is the longest end over all consistent
paths and the first path in priority order that reaches it (gnulib: longest `match_last` that
survives `prune_impossible_nodes`, then `set_regs` with its fail stack). After Astra's findings 1–2:

- **no budget.** An accepted regex always runs to completion. The search is kept polynomial by a
  memo of visited `(node, position, all register values)` at forks: a second arrival with the same
  registers has the same future and lower priority, so it is skipped. The registers are part of the
  key (a memo on `(node, position)` alone is unsound: `^.*\([ab]\).*\1$` on `aba`).
- under `I` the comparison is on the folded bytes (`(a)\1` matches `aA`).
- a backreference counts as nullable: `\1*` is a nullable loop and falls under §2.3
  (`^\(a*\)b\1*$` is refused).

### 2.5 Proof plan for "equal to GNU"

Equality is established empirically against the real binary, at four levels, all in `tests/`:

1. **Regex oracle test** (the core): a generator of random BRE/ERE over a tiny alphabet (`a b c`,
   newline, `|`), with nesting, alternation, all quantifiers, intervals, anchors in all positions,
   word assertions, classes, backrefs; for each regex and each of ~20 short subjects the script
   `s/RE/<\0=&|\1|\2|\3>/` plus variants `g`, `2`, `gI`, `M`, as address, as `//` reuse. Compared with
   gsed: stdout + exit status. Outcomes: same / both reject / sedes refuses (counted, reported as
   coverage) / **DIFF** (a bug: either fixed in the engine or the class moves to "refused").
   Target before v0.1 is called done: ≥ 1,000,000 cases with 0 DIFF, and refusal rate reported.
   Exhaustive part: all regexes up to a small size from a grammar × all strings up to length 6.
2. **Command fuzzer** (a copy of gsed-patch/fuzz/fuzz.py extended): random scripts from the accepted
   command set (N, D, G, x, ranges, `n`, `c`, `a/i`, `q`, `y`, `l`, `w`, `=`, options -n -s -z -E),
   multi-file inputs, missing final newline.
3. **GNU sed's own testsuite**: every test of `testsuite/` whose script sedes accepts must pass;
   the refused ones are listed with the reason.
4. **Sedno as a system test**: `test.sh`, `test-export.sh` with `SED=sedes`, and byte-identity of
   `sedes -f ip/kernelf s8.tasks` with gsed.

The DFA, the group walk and the backtracker are also cross-checked against each other inside sedes
(debug builds: span from DFA == span from backtracker on backref-free regexes; unit tests).

## 3. Execution model (v0.1)

Straight interpreter over a flat command vector with resolved jumps, as GNU's `execute_program`
(same order of effects: append queue, autoprint, `D` restarting without reading, `n`/`N` at EOF as GNU
without POSIXLY_CORRECT, `c` in ranges, missing final newline carried to the output, `q` exit codes).
Pattern and hold space are `Vec<u8>`; `x` swaps; `s` builds into a spare buffer and swaps (GNU does
the same), with the two GNU shortcuts for prefix/suffix deletion. Input through one reader with a
large buffer and `memchr`; output through one buffered writer, flushed per line under `-u`, and `w`
files flushed per line as GNU does.

## 4. Performance, staged, with estimates on Sedno's workload

Cost model of GNU sed on Sedno (measured: sedno-trick, sedno-jit reports): a step ≈ 200 k instr on a
~750 B line: matching `s` 57 %, address tests 13 %, the exit after the last `s` 12 %, routines 19 %.
A regex run = 400–800 fixed + 4.5 instr/byte × up to 3 scans (superset DFA, DFA, re_search) over
the whole buffer even when anchored and missing; a group costs ~1000 instr/matched byte; a
backreference ~2600 per tried position; an address hit runs the full matcher after the DFA.

| stage | what | what it removes | est. step cost | est. total vs GNU |
|---|---|---|---|---|
| GNU sed 4.10 | | | ~200 k | 1× |
| **v0.1** | interpreter; own lazy DFA, one scan; anchored fast fail; groups by reverse DFA + walk on the span; backref = memcmp in a backtracker; swap buffers | 3 scans → 1 at ~2–3 instr/byte; anchored miss O(1); groups 1000 → ~10 instr/byte; no re-match on address hit | 20–50 k (≈ 14 addr × ≤2 k + ≈ 8 `s` × 1–2 k + copies + interpreter) | **4–10×** instr (hypothesis until measured); wall less (memory-bound parts, process start, 2.8 MB script parse ≈ fixed 50–100 ms per process) |
| **v0.2** | script analysis: a run of consecutive `/re/b`-style address tests with no side effects between them becomes one multi-pattern DFA scan that returns the first matching rule; literal prefilters (memchr/memmem for required literals); `s` with constant prefix edits in place; replacement pieces as slices | 14 scans/step → 1–3; | 6–12 k | 1.5–2.5× over v0.1 |
| **v0.3** | pattern space as a rope/piece table of immutable chunks; per chunk and per DFA a cached transition summary (state → state, plus "match seen"); a scan composes summaries of unchanged chunks in O(1) each and only walks the edited head (summaries are memoised per incoming state and serve boolean tests and "no match in this chunk" skipping; a chunk in which a match starts or ends is rescanned, and group data is never summarised); head edits allocate only the new head | scanning and copying of the unchanged ~650 B tail on every command | 2–5 k | 2–3× over v0.2 |

Honesty notes on the table: (a) the v0.1 figure is the best founded (microbench classes exist for
each item); (b) v0.2/v0.3 gains overlap: once anchored fast fail and one-scan are in, the tail is
scanned only by unanchored tests; the v0.3 number is a ceiling until a v0.2 profile exists;
(c) summaries are per (chunk, DFA) and DFAs are per regex, so v0.3 needs v0.2's merging to keep the
number of distinct automata per step small, otherwise the cache does not hit; (d) every stage must
show on `bench/` generics: anchored miss on 100 B/1 kB/10 kB, unanchored literal hit/miss, group of
20 B, swap of two fields, `s///g` over a CSV line, backref duplicate-word finder, 1,000-rule
dispatch script.

Measurements for each stage: instructions, cycles, wall, peak footprint on `sedes -f ip/kernelf
s8.tasks` vs gsed (same output required first), plus the `bench/` table.

## 5. Layout

```
src/main.rs      options, files, exit codes
src/script.rs    sed script parser → commands (refusals live here)
src/exec.rs      interpreter, I/O, append queue
src/regex/parse.rs   BRE/ERE → AST → gnulib-shaped tree (+ classification: nullable loops, backref safety)
src/regex/nfa.rs     prioritized Thompson NFA with assertions
src/regex/dfa.rs     lazy forward/reverse DFA
src/regex/caps.rs    group walk (reverse-DFA guided)
src/regex/bt.rs      backtracker for backreferences
tests/           unit + differential (gsed) + GNU testsuite subset;  fuzz/  generators;  bench/
```

## 6. Prior art: why not a fork of uutils sed or red

- **uutils sed 0.3.0** (Homebrew `uu-sed`, MIT) translates sed regexes to the Rust `regex`/`fancy-regex`
  crates. Measured here: it does not load Sedno's kernel at all (`uu-sed -f ip/kernelf s8.tasks`: in
  the C locale "back-references are not supported in byte mode" at line 1086; in a UTF-8 locale a
  bracket expression containing `[` is mistranslated, "unclosed character class" at line 1112), and
  its matches are leftmost-first, not GNU's: `echo xyz | sed 's/x*\|y/<&>/g'` gives `<x>y<>z<>`
  against GNU's `<x><y>z<>`. The deviation is in the foundation (the regex crate cannot give
  longest matches with groups), so a fork would keep only the command parser.
- **red** (uutils/red, MIT) has its own engine (literal → DFA → backtracking NFA), chosen per regex
  by a syntactic heuristic (`needs_backtracking`); it claims functional compatibility but is not
  built on gnulib's rule (span first, then priority walk). Not built or run here (cloning foreign
  code was not permitted in this session); read only on GitHub.
- sedes' two reasons to exist are exactly what neither has: the gnulib match rule as the
  specification (with refusal outside the verified class), and ownership of the automata for
  v0.2/v0.3. Both projects remain useful as a second source of command-level test cases.

## 7. Review by Astra (Codex), 2026-12-08: findings and what changed

The findings and what changed are listed below.
1. Runtime backtracking budget breaks the contract → removed; register-keyed memo (§2.4).
2. Backref matcher holes (`I` folding, unsound memo, `\1*`) → fixed in §2.4.
3. §2.1 too loose on topology → normative topology and three normative cases in §2.2.
4. Leftmost-start by trying starts is quadratic → start-ordered DFA, one pass (§2.2).
5. sed execution rules as explicit invariants, each with a targeted differential test:
   `a`/`r` text is queued and dumped at the next read, at `q` and at the end of the cycle, discarded by `Q`;
   `N`/`n` dump the queue before reading; each output stream (stdout and each `w` file) has its own
   missing-newline state and a later write first writes the delimiter; `c` in a range prints at the
   range's end (and with `!` every line); `-s` resets line numbers, ranges and hold space per file
   and makes `$` per file; `w` files are created/truncated at parse time, equal names share a stream,
   `s///w` writes only after a successful substitution; under `-z` every "newline" of `l P D N G H =`
   and of the output is NUL (text of `a i c` keeps its own newline); `y` is a 256-entry table, the
   last assignment of a source byte wins; `n`/`N` at EOF follow GNU (print unless `-n`, then quit
   without running the rest); `D` restarts without reading and without the end-of-cycle output.
6. `--version`/`--help`/`v` contradicted the contract → stated exception / refusal (§1).
7. v0.3 summaries overspecified → scoped to boolean tests and skipping (§4).
8. Estimates optimistic → widened, marked as hypotheses; v0.1 is profiled before v0.2/v0.3.
9. Test blind spots → the curated corpus `tests/cases/` covers: all 256 bytes and NUL, `-z`, `I` with
   backrefs, dynamic `//` reuse with and without groups, `M` with `g` (non-zero start offset),
   interval copies and loop-carried registers, the quadratic families, `w` files (content, sharing,
   missing newline), append queue timing, and "refusal happens before any input is read".
   "≥ 1 M random cases, 0 DIFF" is evidence, not proof; the proof obligation is the refusal rule:
   whatever is not covered by a mechanism we model is refused.

## 8. What the differential tests found (v0.1)

Neither this design nor the review predicted these. Each is an answer of GNU
sed 4.10 that no single rule of the model in section 2 gives; where sedes
cannot give the same bytes from a rule it understands, it refuses the regex
at parse time. All are in `src/regex/parse.rs`.

| GNU behaviour | sedes |
|---|---|
| Without `M`, a `$` before text and a `^` after text hold at an embedded newline when the newline is consumed next to them (`s/a$\n/X/` matches `a\nb`, `s/a$/X/` does not): gnulib's transition tables take any newline, its other paths ask `newline_anchor` | refused: `^` after, or `$` before, something that can match text, without `M` |
| GNU sed has two regex readers. dfa.c reads a repetition operator after an anchor as a repetition where regcomp reads a literal, and for `M` addresses the dfa.c answer is returned as it is | refused: repetition operator right after an anchor |
| ``\` `` and `\'` under `M` are line anchors for dfa.c, buffer anchors for regcomp | refused together with `M` |
| `\W` and `\S` match a newline also under `M` (unlike `.` and `[^x]`) | followed |
| `[:alpha:]` without the outer brackets is an error (dfa.c), and dfa.c's `invalid content of \{\}` (exit 4) | an error too |
| A word assertion inside a repetition: `\(\<b*\)\{1,2\}` does not match `bb` | refused: word assertion inside a repetition |
| `\B` after an unbounded repetition: `s/b*\B/[&]/g` on `ab` gives `ab[]`, on `bb cc` an empty match between `b` and the space | refused: `\B` in a regex with an unbounded repetition |
| An optional element that can match the empty string, when groups are read: `(\s()?){2}` gives `\1` one space (the sane answer); the model of section 2 gave two, so here the model is wrong, not GNU | refused when groups are wanted (same class as the loop with a nullable body) |
| An empty left side of an alternation is tried last: `^(\|a)(a*)$` on `aa` gives `\1 = a`, as `(a\|)` does. gnulib keeps the two ways of an alternation sorted by node number, and an empty left side is no node of its own but whatever follows the alternation, which is numbered after the right side. (The fuzzer found it at 1.1 M cases, with an interval around such a group: `\(.\(\|\w\)\)\{3\}`.) | followed (it was a bug of sedes: the model said "left first") |
| `G`/`H` append the missing-newline state of the appended space; ranges `0,/re/` are open before line 1 on every file with `-s` | followed |

The refusals are the price of principle 1. They are counted by the fuzzer
(`sedes refuses N`); a later version can turn a refusal into support only by
a rule that is read from gnulib, written here, and survives the fuzzer.

Diagnostics are not part of the contract: sedes reports script errors in its
own words (`sedes: script error: ...`, exit 1), which is why GNU's tests of
error messages (`compile-errors`, `regex-errors`, `help`) are outside the
subset in `gnu-suite/`.

## 9. v0.1 as measured, and what the numbers say about v0.2

One process, M2, under load (instructions are the firm column). The script
is Sedno's 2.8 MB kernel; `s8` is 230 tasks, `all` the 1,838 of init-prelude.
Outputs byte-identical to GNU sed 4.10 in both.

| | GNU sed 4.10 | sedes v0.1 | |
|---|---|---|---|
| s8: instructions / cycles / wall / peak | 120.7 G / 41.7 G / 13.4 s / 580 MB | 33.7 G / 13.5 G / 4.2 s / 139 MB | 3.6x / 3.1x / 3.2x / 4.2x |
| all: the same | 923.4 G / 317.5 G / 99.5 s / 884 MB | 280.0 G / 103.6 G / 31.8 s / 210 MB | 3.3x / 3.1x / 3.1x / 4.2x |
| whole pipeline (arena-run, 4 jobs), wall | 42.2 s | 19.7 s | 2.1x |

Generic microbenchmarks (`bench/run.sh`, 200k lines): 2.0x to 7.1x fewer
instructions in 13 of 14; `$!N;/^\(.*\)\n\1$/!P;D` is 1.0x (the backtracker
under a back-reference after `.*`).

Profile of s8 (`--features prof`): 17.8 M regex calls, 8,762 regexes used,
no hot one (the top is 7%). The calls were offered 9.2 GB of pattern space
(519 bytes a call) for 33.7 G instructions: the time is scanning, not
per-call overhead and not the interpreter. 11.4 M calls fail, and they come
in runs: 7.2 M of them in runs of five or more failures in a row, 5.0 M in
runs of nine or more.

What follows for v0.2 (the order is by expected gain per risk):

1. Runs of commands that do nothing unless their regex matches (`s` without
   an address, a `t` while the flag is down, `/re/` addresses) scanned once:
   the union of the run's regexes answers "none matches" in one pass and the
   run is skipped; where it answers "some", halve. Upper bound from the run
   histogram: about 5 M of 17.8 M scans. Must keep GNU's "last regex" (the
   empty regex means the last one *tried*), must not skip while the `t` flag
   is up, and must turn itself off for a run whose union mostly matches (a
   hit costs one extra scan).
2. Searching out of looping states with memchr (as regex-automata does) was
   tried: +2% instructions on s8 (runs between the leaving bytes are short
   there), reverted. Worth a generic benchmark with long fields before
   another try; it should be decided per state by the run lengths seen.
3. The back-reference window above: when the group is `.*`-like and the
   reference follows a literal, compare by memcmp from the candidate ends
   instead of the general search.
4. v0.3 (incremental matching over a piece table with per-chunk transition
   summaries) addresses the same 9.2 GB from the other side: most of a
   pattern space is unchanged between two calls. Prototype behind a flag
   only after 1 is in and fuzz-clean.

## 10. v0.2 as built and measured (2026-12-09)

The profile of section 9 was read wrongly: "the time is scanning" was a
guess from bytes offered. Measured by making one kind of call twice
(`--features prof`, `SEDES_DOUBLE=miss|bool|span|caps`, `SEDES_REP=back|walk|fwd|union`)
the 36.1 G instructions of s8 were: calls that match and want the span 9.9 G
(6.5 k each), calls that match and want groups 9.9 G (11 k each), failing
calls 10.1 G (0.9 k each: a memchr over 440 bytes and 18 bytes of automaton),
of all that back-references 6 G (19 k a call). So the order of work changed:
what a match costs first, the runs second.

| step | what | s8 instructions | s8 cycles |
|---|---|---|---|
| v0.1 (b7e7ab2) | | 36.11 G | 13.96 G |
| the scan knows the start | The forward automaton keeps its threads grouped by start, oldest first; the scanner now follows where the oldest group started (transition flags BORN/SHIFT, M_FRESH/M_LOST, see `dfa.rs`), so a match that only needs its span has no backward pass (on s8: none left), and a backward pass for groups stops at the known start. A run of matches (`x*` at the end of a regex signals one before every byte) has its own tight loop instead of the slow path per byte | 28.14 G | 10.93 G |
| runs (`runs.rs`) | see below | 27.8 G | 10.7 G |
| the backtracker does not choose where there is no choice | At a fork, a way whose first bytes (a set per NFA node) do not hold the next byte is not entered: `[^;]*` followed by `;` is a loop, not a recursion per byte with a choice point to come back to | 25.36 G | 10.55 G |
| groups by a walk from the start alone | The same first-byte sets decide the forks of a regex without back-references: if only one way can take the next byte, only that way can be in gnulib's sifted set. Where both can (or an assertion stands before a byte) the walk gives up and the backward pass runs as before; a regex that keeps giving up is asked less and less (doubling). Debug builds run both and compare | 22.48 G | 9.02 G |
| flags in the high bits of a transition | the next state is the entry itself: no shift between two table reads | 22.43 G | 8.71 G |
| literal start | when every match begins with the same two or more bytes, the idle search looks for the first byte by memchr and compares the rest itself, then enters the automaton in the state after the literal | 22.47 G | 8.4 G |
| a state the scan stands in is left by a search | section 9's item 2. Counted first: nearly all of the 430 M bytes the automata walked were steps from a state to itself, 304 M of them in runs of 32 or more (`[^;]*`, `[^~]*`, `.*`). A scan that finds itself in the same state after 4 bytes asks how that state is left (kept per state: 1 to 3 leaving bytes are found by memchr, more by a table of the bytes that stay) and skips to the leaving byte. The same for a state that signals a match before every byte | 19.82 G | 7.0 G |
| the backtracker runs a loop over one set of bytes as a loop | `.*`, `[^;]*` in a regex with a back-reference: while the byte is in the set and the way out cannot take it there is nothing to decide, and nothing to step through node by node | 18.01 G | 6.4 G |
| a regex with assertions waits by a search too | A regex without assertions has one state with no thread alive, left by memchr since v0.1. One with assertions (`x.*$`, `\bword`) has four, by what the last byte was, and walked every byte through the slow path. Now the bytes that start nothing after any byte are skipped, and the scan stands in the state of the last one skipped. `s/x.*$/}/` on 1.4 kB lines: 42 k instructions a line before, 3.8 k after | 16.31 G | 6.2 G |

The whole workload (`all.tasks`): v0.1 307.2 G instructions, 111.2 G
cycles, 34.2 s; now 104.7 G, 41.2 G, 12.7 s (both under load 10 to 14);
output the same. The whole Sedno pipeline (`arena-run` of Init.Prelude, 4
processes, Sedno 9196086, v0.1 and this run alternately under load 14 to
17): 18.9 s and 44.6 s of user time with v0.1, 13.3 to 13.9 s and 26.5 s
with this; at load 7, one row earlier, 14.3 to 15.1 s against 10.0 s. The
rest of the pipeline's time is not sed's.

The 4 bytes: 1 and 16 cost 1 to 2 % more instructions on s8, cycles the same
from 1 to 16, 64 costs 5 %. On `bench/run.sh` it costs one case 12 %
(`s/[a-z]*end$/X/` over words of 1 to 9 letters: stays too short to pay for a
search) and wins 5 to 45 % where fields are long. Two ways to let it adapt
were measured and were worse than the constant on s8 and on the benchmarks:
a state with short stays asked less and less (the asking is the cost), and a
stretch per automaton doubled by a short stay and halved by a long one
(s8 +2 %, the long-field search loses its gain). So it is a constant with a
bounded worst case: one search start per 4 bytes walked.

Tried and taken out again, each measured on s8: a second-byte filter after
the start byte (+0.4 %: the 256 transitions it needs per regex cost more
than it saves), memmem for the literal start (+2 % instructions), the
single substitution made in place (0 %: copying 500 bytes was never the
cost), hot fields first in the engine (0 %, kept as layout).

### Runs of commands that do nothing unless their regex matches

`runs.rs`. A chain is what execution meets from a command on as long as no
regex matches: `s` without an address, a command with one regex address
(past its block for `/re/{`), `t` and labels and `}` in between. Sedno's
kernel has 1,467 chains with 12,755 regexes; most are short (the rules are
already dispatched by hand).

- The stretches that can be passed at once are the aligned blocks of 2, 4,
  8... members. A block's union is one automaton per class of regex (those
  that can only match at offset 0 apart, those with assertions apart, the M
  flag apart), built when the block is first tried. A back-reference enters
  the union as its group's body (a superset: enough to say "no").
- A block is tried while its own record says it pays: m misses and h hits
  seen, u automata, c the scans the block costs without its union when
  nothing matches: tried while m (c - u) > h u. There is no threshold to
  tune. The record is kept for free while the block is not tried (execution
  going through the block without a match is a miss, a match is a hit), and a
  block that keeps matching is watched less and less often (doubling). A
  block that matches goes on to its halves: a bisection.
- GNU's "last regex" is set to the last member passed; nothing is passed
  while the `t` flag is up; the empty regex ends a chain.
- The one constant is how many observations a record holds before it is
  halved (1024). At 256 and 4096 s8 moves by 0.3 %.

Measured against the same build with runs off: s8 -1.4 % instructions
(5.8 M member calls replaced by 2.0 M union scans, of which 1.5 M say "no"),
all.tasks -3.9 %, cycles and wall within noise, peak memory +20 % (the
unions' automata). The upper bound of section 9 was right in scans and wrong
in what a failing scan costs. It stays in because it is correct, adapts by
itself and helps most where chains are long and not dispatched by hand; it
is not where Sedno's time is.

### What is left on s8 (measured at the leaving-byte row: 19.8 G instructions, 7.0 G cycles)

By the same doubling (prof build): failing calls 4.3 G (5.6 M), union scans
1.8 G, address hits 2.3 G (4.0 M), span hits 3.2 G (1.5 M), group hits 4.5 G
(0.9 M), of all that back-references about 3.4 G; the rest is the
interpreter, the parse of the 2.8 MB script (0.8 G) and the building of
automata. The profile is flat: 12 M calls of 0.2 to 0.5 k fixed cost each,
and a cache miss or two per state of an automaton that was last used
thousands of calls ago. In cycles, making every call twice (the second one
warm) accounts for 4.6 G of 7.3 G: the rest is cold memory and the
interpreter.

The two rows after that came from reading the list of regexes by time with
bytes per call next to it (`--features prof`): two shapes stood out at 5 to
7 cycles a byte, and both were general. After them no regex has more than
3 % of the regex time, and regexes with back-references have 12 % together.

What would still pay, in the order of what was measured:
- back-references: the backtracker still runs the whole regex; a regex
  whose only back-reference stands after a part the automaton can bound
  could be split there.
- group hits: 0.9 M calls at 5 k. The forward walk gives up on 13 % of them
  (116 k backward passes); the rest is the walk itself, one node at a time.
- v0.3 (fewer bytes offered: per-chunk summaries) only if a workload has
  long pattern spaces scanned by many automata that fail; on s8 a failing
  call is now a memchr over 440 bytes and costs 0.7 k instructions, most of
  it not the scan.

### The fuzzer since v0.1

`fuzz/fuzz.py` has a third mode, `run`: scripts made of chains of commands
that do nothing unless their regex matches (addresses, `s`, `t`, labels,
blocks, the empty regex in between), which is what `runs.rs` must not change.
5 % of subjects are long (hundreds of bytes). A child's output goes to a
file and the child is killed at 10 s, 512 MB or 16 MB of output; a timeout
of sedes alone is a DIFF. Debug builds check the forward walk against the
sifted walk on every match, so a debug binary is fuzzed too.

## 11. Idea round 12-09 (after v0.2's front ran dry)

Two lists made apart, one from a fresh profile (below) and one by Astra
(Codex, read-only, given the profile numbers and sections 9 and 10, not the
first list), merged and ranked by expected gain per hour. Astra's answer is
kept in `local-data/logs/astra-ideas.out`.

The profile it started from (HEAD 66781d9, s8: 16.29 G instructions).
Instructions by function (PMI sampling): `Engine::exec` 36 % (24 % its own
code), `Fwd::stay` 8.8 %, the interpreter 8 %, `walk_forward` 5.1 %, the
backtracker 4.2 %, `Skip::find` 3.9 %, `Nfa::new` 3.4 %, `match_regex`
2.5 %, libsystem 16 % (memcmp, memmove, malloc). Wall samples on all.tasks:
memcmp 4.8 % (the compare of the literal start after its first byte),
memmove 5.6 %. Commands executed on s8: 20.7 M (8.7 M with an address;
6.5 M `{`, 4.0 M `}`, 2.7 M labels, 2.3 M `b`, 1.9 M `t`, 3.0 M `s`; `G`,
`H`, `x` together 0.27 M). Of 1.70 M substitutions that rebuilt the buffer
the part before the match was 75 bytes on average, the match 80, the part
after it 348. 3.7 % of the regex calls ask a regex again about a buffer it
has already been asked about.

| # | idea (M: this list, A: Astra's) | estimated ceiling | measured | verdict |
|---|---|---|---|---|
| 1 | M: the literal start compared byte by byte, not by a call of memcmp for 2 or 3 bytes | 3 to 4 % wall | s8 -4.0 % instructions | kept |
| 2 | M, A: byte classes refined by the bytes of a set (or of its complement), not by 256 questions per set | 3.4 % | s8 -3.5 % (with 3) | kept |
| 3 | M: nothing freed at exit; the registers not copied at a group's end where no group is optional (A's "lazy register snapshots" in its plain form) | 1 to 2 % | s8 -1.7 % | kept |
| 4 | M: what a search has found out about a byte is remembered until the pattern space changes (`Occ`: the first 5 places of a byte, lazily, never a search that would not have been made anyway). A's "q-gram facts per generation" is the eager form of it | 4 to 6 % (A: 25 to 35 %) | s8 -2.0 % | kept; the eager form is dead by arithmetic: a bitmap of a 440-byte buffer costs over 1 k instructions, a buffer lives for 4 to 5 calls, and a failing call that finds its byte remembered costs under 100 |
| 5 | M: the literal start kept in the regex's own entry: a call that cannot match reads nothing of the automaton | cycles only | s8 +0.5 % instructions, -2.4 % cycles; all.tasks +0.7 %, -3.1 %, wall -3.9 % | kept for the wall (the instructions are the price) |
| 6 | M: one match replaced where it stands, the shorter side moved (section 10 had the in-place edit at 0 %: it moved the tail) | 3 % wall | s8 -1.3 % instructions, cycles within noise; bytes moved 60 MB instead of 850 MB | kept: general (an edit at the front of a long line no longer copies the line) |
| 7 | M, A: profile-guided build | 5 to 10 % | trained on bench/run.sh alone: s8 -7.5 % instructions, -3.7 % cycles; all.tasks -8.3 %, -4.5 %, wall -4.5 %. Trained on s8 itself: -10.2 % | kept as `bench/pgo.sh`; `cargo build --release` is unchanged |
| 8 | M: a leaving byte looked up in `Occ` by `Fwd::stay` | 1 to 2 % | s8 +0.9 % | taken out |
| 9 | A, M: results kept per (regex, buffer generation) | A: 5 to 25 % | shadow count: 3.7 % of calls repeat, 2.8 % usable: about 1.3 % | not built |
| 10 | A: plans for common shapes (`^[^x]*x` + literal) | A: 8 to 18 % | anchored misses are 0.88 M calls of 390 instructions: 2 % at most | not built |
| 11 | A, M: a compact command array; labels and `}` skipped at parse time | A: 7 to 11 % | 6.7 M no-ops of about 12 instructions: 0.5 %; the rest not measured | open (one cheap part done: a command with one address does not read its range state) |
| 12 | A: copy-on-write hold space | 2 to 4 % | `G`/`H`/`x` are 1.3 % of the commands | dead on this workload |
| 13 | A, M: back-reference regexes split at the reference | 4 to 8 % | not tried (section 10) | open |
| 14 | M: `walk_forward` loops by search; fewer walks given up (13 % of group hits still take the backward pass, and a group hit costs 3.3 k instructions) | 2 to 4 % | not tried | open: the dearest kind of call left |
| 15 | A: compact transitions (`u16`), hot fields together | 5 to 15 % cycles | not tried; row 5 took the part that was cheap | open |
| 16 | M: the parse of the script (0.8 G on a 2.8 MB script) | 2.5 % of s8, 0.4 % of all.tasks | not tried | open |
| 17 | M: the fixed cost of a cycle (265 instructions a line for `$p`: memchr and memmove on a short line) | generic benchmarks only | not tried | open |
| 18 | A: compiled replacement emitters; borrowed input lines, vectored output | 1 to 2 % each | not tried | low |
| 19 | A: tagged forward automaton for groups; piece table with summaries (v0.3) | large, 80 to 200 h | - | deferred, as in section 10 |

Dead before the round (section 10): memmem for the literal start, the
second-byte filter, hot fields first, the two adaptive stretches.

### What the round changed

| | s8 instructions / cycles | all.tasks instructions / cycles / wall / peak |
|---|---|---|
| 66781d9 | 16.29 G / 6.0 G | 104.7 G / 40.2 G / 12.3 s / 212 MB |
| after rows 1 to 6 | 14.47 G / 5.6 G | 94.8 G / 36.4 G / 11.2 s / 212 MB |
| the same, `bench/pgo.sh` | 13.37 G / 5.2 G | 87.0 G / 34.7 G / 10.6 s / 212 MB |

(cycles and wall: the least of 3 to 5 runs taken in turn, load 10 to 14.)

`bench/run.sh`, instructions against 66781d9: 20 of 20 the same as GNU;
9 rows unchanged, 7 better by 1 to 13 % (`/zzz/p` -13 %, back-reference
-6 %, groups -6 %, many commands -5 %), 4 worse: `s/[aeiou]/_/g` +6 %,
hold space join +4 %, the swap of two long fields +3 %, `s///g` over long
fields +3 % (a call has one more argument and the buffer's changes are
told; not looked into further). The profile-guided build is better than
66781d9 in 19 rows and equal in one, by 2 to 27 %, but it was trained on
these rows: its figures on s8 and all.tasks are the ones that say
something. Sedno's own suites on the build without the profile: test.sh
360 passed, test-export.sh 114 passed, arena-run of Init.Prelude accepts
1,965 declarations.

Two things found on the way, neither a gain:

- Row 6 at first let the cut-off front of the buffer grow without bound
  (all.tasks: 318 MB against 212). The same had been true since v0.1 of
  `D` and of the deletion of a prefix by `s`: `$!N;P;D` kept the whole
  input (35 MB on a 23 MB file, GNU 1.5 MB). Now the front that was cut off
  is never longer than the text (`Line::cut_front`): 1.6 MB.
- The fuzzer found `s/.$|(a)/<&|\1>/` on "ca": GNU gives the group the a,
  the model gave it nothing (the first alternative matches too). gnulib
  duplicates what follows an assertion, the end of the regex included, and
  reads the groups off the paths to the end with the lowest number, which
  is the one reached without an assertion. A regex that can end both past
  an assertion and without one now has its groups refused, like the
  nullable loops of section 2.3 (`parse::ends`); its span is unaffected.
  With two ends past assertions (`(.)$|(a)$`, `(.)$|(a)\>`) the first in
  priority order wins in GNU too.

## 12. Second round 12-09 (rows 11, 13, 14 and 15 of section 11)

Each row measured against the one before it; cycles and wall are the least
of 5 to 7 runs taken in turn (load 6 to 12).  Outputs of s8 and all.tasks
unchanged throughout.

| step | what | s8 instructions | s8 cycles |
|---|---|---|---|
| d56cc28 | | 14.47 G | 5.6 G |
| the forward walk comes back (row 14) | Where two ways can both take the next byte the walk used to give up, and a regex that kept giving up was asked less and less: on s8 13 % of the group hits (114 k of 831 k) took the backward pass, nearly all of them "waited", not tried. Now the first way is tried and the other remembered: a stack of ways not taken, each with the places it may be taken at (a loop over one set of bytes is one entry for its whole stay, the highest place first), and a trail of what the registers were. The path found is the first in priority order that ends where the match ends, which is what the sifted sets give; debug builds still compare the two on every match. A loop over one set runs to the first byte outside it by a search (memchr for sets that leave out one to three bytes). A way out of a loop is not tried nearer the end of the match than the shortest way from there to the end of the regex (`minlens`): `\([0-9]*\)\([0-9]\)\([0-9]\{3\}\)` leaves its loop at the right place at the first try. The walk gives up when coming back has cost 8 steps a byte of the match, or at a fork with an assertion (none on s8). On s8 37 walks of 831 k are left to the backward pass | 13.92 G | 5.3 G |
| the backtracker's loops by a search, and nothing past the twin's end (row 13, the cheap part) | A loop over one set of bytes in a regex with a back-reference runs to the first byte it cannot take by memchr; no path goes on past the end of the twin's match (no match of the regex from this start ends later). With the walk's shortest ways | 13.60 G | 5.2 G |
| what the interpreter reads of a command, in 16 bytes (row 11) | `Hot` in `exec.rs`: the kind of address (none, one regex, anything else), the negation, whether a chain of `runs` starts here, the regex site, where a jump goes and what the next command is, both past the labels and `}` that stand there. A command whose one regex address does not match, a jump and a `t` read nothing else of the command (88 bytes, somewhere in 9 MB of them) | 12.93 G | 4.9 G |
| how a state is left, in the state's own row (row 15, the part that paid) | `Fwd::stay` took 15 % of the time in samples, and it is not the search: it divided to find the state's number, read two tables with it and then searched. The answer is now one word in the last column of the state's row (which the scan has just read): kind, how many bytes leave, the bytes | 12.86 G | 4.78 G |

all.tasks: 94.8 G instructions, 36.4 G cycles, 11.2 s before; 83.1 G,
30.6 G, 9.4 s now (-12 %, -16 %, -16 %), peak 195 MB against 212.

`bench/run.sh` against d56cc28, instructions: `$!N;/^\(.*\)\n\1$/!P;D`
-35 %, the swap of two long fields -49 %, the third of the long fields
-81 %, the hold space join -8 %, `/zzz/p` -8 %, `:a;s/...;ta` -4 %, six
rows -1 to -4 %; worse: the back-reference row +0.9 %, many commands
+0.7 %, three rows +0.2 to +0.4 %.  Of the four rows that section 11 left
worse than 66781d9, three are now better than it; `s/[aeiou]/_/g` is still
+4 % (15 instructions a match more, of 350: the call has two more
arguments since the memory of byte places; not pursued, a match there is
mostly the copying of the pieces).

Tried and taken out, or not built:

- The literal start of a command's regex copied into its `Hot` entry, so
  that a call that cannot match reads neither the site nor the regex: s8
  +0.5 % instructions and no cycles, all.tasks +0.5 % and -1.5 % cycles.
  70 lines that repeat what a failed call leaves behind (the last regex,
  the armed run): taken out.
- A stretch of 3 or 8 bytes walked before the backtracker's loop searches:
  the same as searching at once.
- The system's memchr for the memory of byte places: +3 % instructions.
- Transitions of 16 bits (row 15): not built.  A scan reads one entry of
  a state's row unless it stays, so a narrower row saves a cache line only
  where two states' entries would come to share one; with rows of 25
  entries they seldom would.
- Splitting a regex at its back-reference (row 13 proper): not built.
  After the two rows above the backtracker is 2.5 % of the samples on
  all.tasks and no regex with a back-reference has 1 % of the regex time.

A warning about the profiles: sampling by instructions retired (PMI) puts
the samples after mispredicted branches.  It showed `Occ::next` at 48 % of
`many commands`; the search it stands for is a tenth of that.  Samples by
time (`sample`) or by cycles agree with each other and with what changes
when code is removed; section 11's shares by function are of the first
kind and overstate whatever follows a branch that is hard to predict.

What the cycles show now (s8, PMI on cycles): `Engine::exec` 32 %,
`Fwd::stay` 11.5 %, `Regex::exec` 9.4 %, `Occ::next` 6.3 %, the
interpreter 6.2 %, `walk_forward` 5.3 %, the backtracker 2.8 %,
`Runs::enter` 2 %, the script's parse about 4 %.  Within `Engine::exec`
the step through the table (`trans[s + cls[b]]`) is 9 to 10 % of all
cycles and the first read of an automaton's own memory 3 to 5 %: a call
walks a dozen states, each row in another cache line of an automaton last
used thousands of calls ago.  What is left is that shape: fewer lines per
call (states that only one byte continues kept as bytes to compare, not as
rows; the hot fields of an automaton next to its literal start), not
fewer instructions.

## 13. Third round 12-09 (night): start-up, appended buffers, long buffers

What the pipeline that uses sedes most (Sedno) showed once the engine was
no longer its bound: 1,069 launches of sed for one run, 55 of them parsing
a script of 2.9 MB; and, on larger inputs, a pattern space and a hold
space of a megabyte read again at every step.  Nothing below knows of
that script: each change is to something any long script or long buffer
meets.

Measured on the same inputs as before (s8: 230 cycles, 12 M regex calls;
all.tasks: 1,838 cycles, 89 M calls; start: the 2.9 MB script on an empty
input).  Instructions, least cycles of the runs, peak memory:

| build | s8 | all.tasks | start |
|---|---|---|---|
| d56cc28 (section 11) | 14.47 G, 5.59 G, 133 MB | 94.8 G, 36.4 G, 212 MB | 697 M, 238 M, 52 MB |
| section 12 (n8) | 12.86 G, 4.78 G, 133 MB | 83.1 G, 30.6 G, 195 MB | 604 M, 151 M, 52 MB |
| this section (n18) | 12.01 G, 4.68 G, 116 MB | 81.8 G, 32.4 G(*), 177 MB | 364 M, 96 M, 37 MB |
| n18 with mimalloc | 11.69 G, 4.64 G, 112 MB | 81.3 G, 32.3 G(*), 174 MB | 277 M, 84.5 M, 37 MB |

(*) measured beside two fuzzers and another agent's runs; the pair on one
line was interleaved, lines are not comparable in cycles to each other.

### Start-up: 238 M cycles to 96 M

- `anchors` asked `can_consume` of the left side of every concatenation
  from the top: quadratic in the length of a regex.  Now it returns it on
  the way (604 M instructions, 151 M cycles).
- One pass (`shape`) says which kinds of node a tree has; the walks for
  word assertions, loops, groups and ends past an assertion are not made
  over a tree that has none of them.
- The script reader copies what stands between two bytes that mean
  something (delimiter, backslash, newline, `[`, `&`) in one piece, found
  by memchr: most of a long script is the text of replacements.
- `Ast::Lit`: two or more bytes one after the other are one node.  A
  script of thousands of regexes is mostly such text, and a node for
  every byte and another for every join was 700 k allocations at the
  parse and the walk of every analysis.  The NFA built from it is the one
  built from the chain it stands for, node for node; debug builds parse
  every regex both ways and compare what is known of the tree and the
  automata of both (with and without M).  Peak memory of the long runs
  went down by 17 MB with it.

What is left of start-up (cycles): the regex parser about a third, the
reader a third, the allocator a sixth.

### Allocations

Counted behind the `prof` feature (a counting global allocator, by phase).
On s8: the parse 696 k, building automata while running 679 k, the unions
of runs 1.8 M (before `Lit`), and in the steady state nothing: the result
of `s` 2 allocations and 12 reallocations in the whole run, reading,
appending and the hold space 3, the regex calls 21 k in 12 M (scratch
that grows).  So there is no allocation per cycle or per call to remove;
what there is belongs to building, once per regex used.  The `Rc<[u32]>`
keys of the DFA states are in that: `Fwd::compute` and `intern` together
are 1.2 % of s8's cycles, an arena for them was not built.

mimalloc (feature `mi`; the default build keeps the one dependency):
start −24 % instructions and −12 % cycles, s8 −2.6 % and −0.9 %,
all.tasks −0.6 % and −0.5 %, wall the same within the noise.  Its options
(purge delay, eager commit, arena reserve, large pages) changed nothing
measurable and none is set.  It pays where a run is mostly start-up.

### A pattern space that only grew (v0.3 lite)

`N` and `G` add to the end of the pattern space.  `Occ` has an epoch that
only a change elsewhere advances; within an epoch a regex that found no
match keeps where its forward automaton stood at the end (`Saved`), or
that its literal start stands nowhere, and the next search of the same
regex from the same place reads only what was added.  The state after a
byte does not depend on what follows it (an assertion at the old end is
decided by the transition on the next byte), a dead state stays dead, and
a search that stood idle looking for a literal looks again from so far
back that a literal across the old end is found.  Regexes with
back-references are left out.  Debug builds run every such search again
from the start and compare.  The plain call is as it was: the bookkeeping
is in a function of its own that is entered only once the buffer has
grown.

| `:a;N;/END/!ba` (never matches) | 1.4 MB | 4.1 MB | 97 MB |
|---|---|---|---|
| GNU sed 4.10 | 75.4 G instr | 682 G instr | (quadratic) |
| sedes before | 4.08 G | 36.8 G | (quadratic) |
| sedes now | 0.03 G | 0.06 G | 1.01 G, 198 MB |

`:a;N;$!ba;s/\n/,/g` was linear already (no regex in the loop): 97 MB in
1.6 G instructions, 295 MB.  The fuzzer has a mode for this (`grow`:
loops of `N` with tests that mostly fail, runs of `N` and `G`).

### Long buffers: measured ceiling

The case: a megabyte of small records in the hold space, and for every
input line `G`, then a regex that looks one record up by a key taken from
the line (`^\(key part\)...\n.*{v \2|\([^}]*\)}.*`), 2,000 look-ups
(local-data/hold):

| 1 MB of records | per look-up | instructions | peak |
|---|---|---|---|
| GNU sed 4.10 | 177 ms | (353 s in all) | 13 MB |
| GNU, `G;s/\n.*//` alone | 9.5 ms | 380 G | |
| sedes before | 7.3 ms | 157 G | 117 MB |
| sedes now | 55 µs | 1.29 G | 4 MB |

What it was: the backtracker walked `.*` to the end and came back a byte
at a time, 78 instructions a byte; and the forward scans of the address
and of the twin without the reference read the megabyte through the
table.  What changed:

- A loop over one set of bytes, entered where it has far to go, is left
  by a search from the end of its run downward for what must follow it
  there: the single bytes after the loop and the text of a group already
  closed that a back-reference asks for again (here `{v -123|`).  The
  order of the ways out is the one the walk had (the longest run first),
  so the first path found is the same.  The search goes forward (the
  vector search) through pieces of 16 kB taken from the end.
- A forward scan stops when the oldest group of its state has reached a
  loop over every byte that only the end of the regex follows (`LV_TAIL`
  in the state's own row): the rest of the buffer is matched whatever it
  holds.  Debug builds scan on and check that.

What is left of a look-up is the copy that `G` makes (about 20 µs a
megabyte, 40 % of the samples) and the search itself (16 GB/s, 57 %).
Both are one pass over the buffer.  A `G` that does not copy would take
the first away; nothing in a sed takes the second away, since the regex
does not say where the record is.  A script that keeps thousands of live
records pays a pass per look-up; the engine's part of that is now the
speed of memory.

Chunk summaries (per-chunk maps of the automaton, recomputed for the
edited chunk only) were not prototyped: with the scans above at memchr
speed where a literal is known, the tests that would gain are those with
no literal at all, and a map per chunk costs a table of states for every
regex and chunk.  A second thing was measured on a real heavy case (a
proof by reflection, 60 s of it): 49 % of the regex time is one `s///g`
whose 15,000 matches each cost a call (37 ns), and 40 % is a block of 100
`s/{v -\([0-9]*NN\)|/.../g`, each passing a hundred occurrences of its
literal start for one match.  For the first, the cost of a match in
`s///g` is the entry and exit of the engine (124 cycles a match on a
microbenchmark of 4.8 M dense matches, of which the search for the
closing byte is 45 %); reading the first bytes eight at a time before the
vector search gained 5 % cycles for +1.7 % instructions elsewhere and was
taken out.  For the second, a search by the rarer literal inside the
regex (`46|`) and a check backward would pass the hundred at once: not
built.

### Taken out or not built

- Remembering "no literal start" per regex without the grown-buffer gate:
  +2 % instructions on s8 (every miss paid the bookkeeping).
- An inline eight-bytes-at-a-time search before memchr (above).
- mimalloc options set in code: no effect.
- Transitions of 16 bits, a compact command array beyond `Hot`: as in
  section 12, not built; the cycles are in first reads of cold rows.

### Costs

`N;P;D` with a back-reference (`/^\(.*\)\n\1$/`) on short lines: +6.5 %
instructions (the search for the ways out is set up for a run of a few
dozen bytes).  Everything else in bench/run.sh is within 1 % of the
round before.

### The profile-guided build, short runs and a long one

`bench/long.sh` is one long process: 600 guarded rules that rewrite a
tagged line step by step, 1.2 M steps (GNU 276 G instructions and 31 s,
sedes 93.5 G and 7.6 s).  `bench/pgo.sh` trains on it besides
`bench/run.sh`.  On inputs that neither has seen:

| build of the same source | s8 | all.tasks | start |
|---|---|---|---|
| plain | 12.05 G, 4.68 G cycles | 82.0 G, 32.0 G | 367 M, 99 M |
| PGO, short runs only | 11.29 G, 4.54 G | 76.5 G, 30.3 G | 363 M, 103 M |
| PGO, short and long | 11.21 G, 4.53 G | 75.8 G, 29.7 G | 361 M, 100 M |

The long run in the training is worth 0.7 to 0.9 % more instructions and
up to 2 % cycles on the long input; start-up is not moved by either.

### Found and left open

- `bench/long.sh` spends 93 % of its regex time on misses of its 600
  guards, one by one: a chain is passed as a whole only while no
  substitution has been made since the last `t`, since a `t` between its
  members is passed too.  A chain with no `t` in it needs no such
  condition.  Tried: the long run falls from 93.5 G instructions to
  13.5 G, but s8 costs 2.0 % more instructions and 4 % more cycles and
  12 MB (chains now entered there that do not pay).  Not kept as it is
  (local-data/patches); the chain's own count of what a pass saved should
  decide, as it does for the others.
- The look-up fuzzer found a search that GNU sed answers at once and
  sedes does not end within a gigabyte:
  `/^\(.*\)\n\(.*\n\)*{v \1|/` on 4 kB.  It is not of this round (the
  build of section 12 does the same).  The memo of the backtracker is
  keyed by all registers, and the loop around the second group makes a
  new key of every round.  Keying by the groups that a back-reference
  names is sound where no group is optional and was tried; here the
  group is under a star, its end puts registers back from a copy, and
  which registers what is to come depends on needs the analysis of where
  a group's start is still read.  Open.

## 14. Fourth round 12-09 (morning): the backtracker's memory, chains after a substitution, a text inside the regex

Measured on the same inputs as section 13; cycles and wall are the least
of 5 to 7 runs taken in turn (load 7 to 15, two fuzzers beside).

| build | s8 | all.tasks | `bench/long.sh` |
|---|---|---|---|
| section 13 (n18) | 12.01 G, 4.56 G cycles, 1.39 s, 118 MB | 81.6 G, 30.3 G, 9.2 s, 181 MB | 93.5 G, 7.6 s |
| the backtracker (n20) | 11.97 G, 4.56 G, 1.39 s, 118 MB | 81.6 G | 93.5 G |
| chains (n23) | 12.03 G, 4.51 G, 1.38 s, 116 MB | 81.8 G, 30.8 G, 9.4 s, 168 MB | 13.6 G, 1.1 s |
| the text inside (n24) | 11.94 G, 4.53 G, 1.37 s, 116 MB | 81.4 G, 32.4 G(*), 10.3 s(*), 166 MB | 13.6 G, 1.1 s |

(*) taken beside n20 at a higher load: n20 had 32.6 G and 10.3 s in the same turn.

### The backtracker's memory

`/^\(.*\)\n\(.*\n\)*{v \1|/` on 1.5 kB (GNU sed: 22 M instructions) took
over 2 GB and did not end.  Three things, each general:

- **The key of the memo.**  It was all registers and the copy gnulib keeps
  of them; a loop around a group made a new key of every round.  What is
  to come reads the registers in two places only: a back-reference reads
  both ends of its group, and the end of a group reads its start (an empty
  round of an optional group puts all registers back from the copy made
  at the last end that was not empty) and decides whether that copy is
  made.  A group that cannot be empty always takes the first branch
  there.  So, where no optional group can be empty, the copy is never
  read and the key is the groups that a back-reference names (`bt_key`);
  where one can, the key is those and the groups that can be empty, in
  the registers and in the copy: each step keeps the key a function of
  the key before.  A place reached again with the same key has no end
  the first visit did not find, and the answer is the first path to the
  longest end, so nothing changes but what is skipped.  (The attempt in
  `patches/memo-refd.diff` had the first half: it fell back to the full
  key for any optional group, and a group under a star is one.)
- **A run entered again.**  A loop over one set of bytes whose ways out
  are tried from the end of its run down (section 13) is entered again
  further on, in the same run, by the next round of an outer loop.  Every
  way out from there up has been started already (`cover`: per loop, end
  of run and key, the lowest place entered).  Without it each round cost
  the length of the run in memo look-ups.
- **A loop that cannot be left.**  A fork whose first branch only ever
  comes back to the fork is left by its second branch, here or later:
  the bytes that must stand there (single bytes, and the text of a
  closed group that a back-reference asks for, groups opened inside the
  loop apart) must stand somewhere ahead (`can_leave`).  The first 16
  bytes are searched for and the place found is kept, so the rounds of
  one loop, and the same loop after another group has ended elsewhere,
  share one pass over the buffer.  Asked every time with the memo;
  without it (the first, bounded attempt) as often as the answer has
  been no: a yes doubles the forks let by.  Asked always it cost 0.26 %
  of s8.
- The memo, the interned keys and the covers are emptied at 1 M entries
  (forgetting costs time, never the answer; the numbers of keys are not
  given out twice).  (Section 15 gives it the room of the buffer instead.)  Debug builds with `SEDES_BT_MEMO` set run the search
  with the memo first and compare it with the search without.

| the regex above, hold space of | 0.7 kB | 5.6 kB | 45 kB | 179 kB |
|---|---|---|---|---|
| GNU sed 4.10 | 22 M instr, 3 MB | 37 M, 5 MB | 163 M, 23 MB | 585 M, 55 MB |
| sedes before | > 2 GB, killed | | | |
| sedes now | 21 M, 1.5 MB | 23 M, 1.6 MB | 55 M, 2.3 MB | 164 M, 4.4 MB |

A stress of 14 such shapes on inputs of 1 to 30 kB (loops around groups
before a back-reference): 900 cases, none slower than GNU by more than
the start-up, none different.  Cost: `$!N;/^\(.*\)\n\1$/!P;D` +2.5 %
instructions (the search for the ways out does more per call); s8 -0.3 %.

Found by the fuzzer on the way (it is older than this round):
`((|_cb)()ba+)?\2` on "xba".  GNU finds no match: its loose rule lets `\2`
match the empty occurrence of the group it sees at offset 0, the exact
walk cannot make that match, and no later start is tried (section 2.4).
A back-reference whose group a path can go round is now refused
(`surely_set`: the groups that every path has closed where the reference
stands).

### Chains after a substitution

A chain with no `t` between its members can be passed whatever the `t`
flag says (section 13 found it: 7 times on `bench/long.sh`, +2 % on s8).
What was needed to keep the one without the other:

- **Costs, not counts.**  A block was tried while m * (c - u) > h * u
  with c and u counted in scans.  A scan is now a call (`CALL`, 16 steps)
  and the bytes of the pattern space weighed by how its automaton passes
  bytes that start nothing (`Regex::weight`: 1/64 where a literal start
  is looked for before any automaton is read or the regex is anchored,
  1/8 for a search for one to three bytes, 1/2 for a table of bytes, 1
  through the automaton).  Three commands that each look for their own
  literal are cheaper than one union that reads every byte.  Alone: s8
  -0.2 %.  (A counter of what searches really cost, kept by the engine,
  was tried first: +0.7 to 2 % on s8 for the keeping; the weights are
  read from the regexes when a chain has been entered 1, 2, 4, 8... times.)
- **Two records.**  A block keeps its misses and hits apart for the two
  states (before a substitution in the cycle, after one), and `enter` is
  compiled once for each.
- **A union made after a substitution** only when the tries so far, had
  they been made, would have saved what making it costs (`BUILD`, 1024
  steps a member; the sum is never halved).  A union the other state has
  made is used.
- **A member that is let be costs nothing.**  A member where nothing is
  tried and nothing is due to be watched used to count its visits down
  (a load and a store in the interpreter at every visit: that, not the
  unions, was most of the +2 %).  Now its command is told (`Hot::chain`:
  two bits "entered", two bits "of a chain passed in this state") and
  reads nothing of `runs` until a clock says to look again: the clock is
  the enters, the cycles (while anything waits) and the jumps back, and
  the time is the count the member would have counted down.  While a
  block is watched every member is entered as before.  A block that
  cannot pay at these costs (c <= u) is let be for longer and longer
  while it misses, as one that keeps matching always was.
- Tried and taken out: a judge per chain (a balance of what passing
  saved against a charge per enter, the chain sent out when in debt).
  It never fired on s8 (the chains there do pass something) and it sent
  the dispatcher out when the charge was 4 times what it was set to:
  fragile, and the per-member rule above does its work.

| | s8 instructions | s8 cycles | `bench/long.sh` |
|---|---|---|---|
| before | 11.97 G | 4.56 G | 93.5 G, 7.6 s |
| now | 12.03 G (+0.5 %) | 4.51 G | 13.6 G, 1.1 s (GNU: 275.7 G, 32 s) |
| `CALL` 4 / 64 | 12.13 G / 12.08 G | | 14.4 G / 13.9 G |
| `BUILD` 256 / 4096 | 12.03 G / 12.01 G | | 14.1 G / 13.9 G |

The +0.5 % of instructions on s8 is the chains that are entered after a
substitution and pass a few members a time: by the weights they pay, by
the count of instructions they come out even or slightly behind; cycles
and wall are level.  all.tasks: +0.2 % instructions, peak 168 MB against
181.  `bench/run.sh`: every row within 0.8 % but the one above.

### A text inside the regex

Of a heavy case (section 13) 40 % was a block of 100
`s/{v -\([0-9]*NN\)|/\1|/g`, each passing a hundred occurrences of its
literal start for one match.

- A regex with a literal start also has, often, a run of fixed bytes
  that every match holds further on (the tree read as a sequence at the
  top, groups being their bodies: `inner_literal`).  Where the literal
  start stands and that text does not, there is no match, and one search
  for the text says so (`Regex::inner_stands`).  What was found is kept
  while the buffer is the same; a regex whose text mostly stands is
  asked less and less (a yes doubles the calls let by, a no ends that).
- Where the regex begins: literal start, a loop over one set of bytes,
  the text, and neither the last byte of the literal start nor the last
  byte of the text is in the set (`Jump`), an occurrence of the text
  belongs to a match only if the bytes before it, back to the first the
  loop cannot take, end the literal start; and the first occurrence that
  fits gives the leftmost place a match can begin.  The search goes on
  from there: the hundred starts before it are not walked.  Debug builds
  ask the automaton from the place it was given too, and compare.

| | GNU sed | before | now |
|---|---|---|---|
| 100 commands `s/<k \([0-9]*NN\);/\1;/g`, 3,000 lines of 20 to 100 records (2.5 MB) | 8.40 G instr, 0.63 s | 2.68 G, 0.19 s | 0.60 G, 0.06 s |
| the same, 5 endings only (95 commands never match) | 2.70 G | 0.36 G | 0.35 G |
| s8 | | 12.03 G | 11.94 G |
| the heavy case, regex calls done in 40 s | | 415 M | 574 M (+38 %) |

`bench/inner.sh` makes the first two rows.  In the second the union of the chain already answered for the
commands that never match.  What is left of the heavy case is its one
`s///g` with 15,000 matches a call (section 13).

### Not built

- **`G` without a copy.**  The copy is 40 % of a look-up in a megabyte
  of hold space.  The engines read one slice; a pattern space in two
  pieces is the piece table of section 10.  The cheap form (the copy of
  the last `G` still stands behind the end of the buffer: only the
  length is put back) needs the line before it to be as long as last
  time and the buffer not rewritten between, and the look-up's own `s`
  rewrites it.

## 15. Fifth round 12-09 (morning): the two losses taken back, the memory's room, and a stress against GNU sed

Two things of sections 13 and 14 broke "no losses": `$!N;/^\(.*\)\n\1$/!P;D`
had gone from 508 M instructions to 543 M and then 555 M, and the
backtracker's memory was emptied at a fixed million entries.  A third
came out of testing the second: single searches up to 67 times slower
than GNU sed.

Instructions; cycles and wall are the least of 3 to 5 runs taken in turn
(load 15 to 30: two fuzzers and other agents' runs beside).

| build | s8 | all.tasks | `N;P;D` row | back-reference row | `bench/long.sh` | stress, 523 cases |
|---|---|---|---|---|---|---|
| section 12 (n8) | | | 507.8 M | 6,558 M | | |
| section 13 (n18) | | | 542.8 M | 6,405 M | | |
| section 14 (n24) | 11.94 G, 4.64 G cycles, 1.46 s, 115 MB | 81.40 G, 32.7 G, 10.6 s, 165 MB | 555.2 M | 6,412 M | 13.63 G | 34.7 G, worst 44 times GNU, 59.5 MB |
| now (n26) | 11.88 G, 4.62 G, 1.46 s, 115 MB | 80.89 G, 32.4 G, 10.3 s, 164 MB | 479.4 M | 5,599 M | 13.32 G | 13.1 G, worst 2.7 times GNU, 3.9 MB |
| GNU sed 4.10 | 120.7 G | 923.4 G | 12,900 M | 14,430 M | 275.7 G | 62.4 G |

The other rows of `bench/run.sh` are within 0.3 % of n24 (`local-data/rows.sh`
prints them to a tenth of a million; `run.sh` rounds to 10 M).
`bench/inner.sh` 0.60 G and 0.35 G, the look-up in a megabyte of hold space
1.285 G and 3.9 MB, start-up: all as before.

### `N;P;D` with a back-reference

The sampler does not attach on this machine any more, so the call was
taken apart by leaving parts out (the answers change, the count of what
is left does not): of 2,640 instructions a line (with the second change
below in), 845 are the cycle, 190 the call, 600 the twin without the
reference (it has to find the longest end), 90 the set-up and 915 the
search itself, five steps of it.

- **The registers are put back one at a time.**  Every start and end of a
  group copied all registers and their copy to the trail, and coming back
  copied them again.  Where the copy is never read (no optional group can
  be empty: `track`), the end of a group changes its own register only:
  the trail takes that one.  528 M to 489 M.
- **What must follow a loop is read from the regex once.**  The bytes
  that stand at a loop's way out were collected at every call (`needle`).
  Where no register has a part in them they are known when the regex is
  built (`BtLoop::nk`): one byte here, and the search for it starts at
  once.  555 M to 528 M.
- **The search is not started again.**  (Below.)  489 M to 479 M: the
  checks for "out of steps" on every way back are gone.

With these the search for the ways out (section 13) costs less than the
walk it replaced, on a run of 70 bytes too (489.3 M against 496.6 M with
the search switched off): nothing has to choose between them.

### The room of the memory

The fixed million is gone; so is, after a wrong turn, the first rule
that replaced it.

- **The wrong turn.**  Room for 4,096 entries, doubled when the memory
  has cut short as many paths since the last time as it took entries,
  emptied when not.  At 1,024 one of the stress cases
  (`s/^\(.*\) \(\(.*\) \)*\1\n/<\1>/` on 16 kB) did not end in 40 s,
  where it takes 0.01 s: its 7,151 entries pay late, the memory was
  emptied before they did, and a search that forgets what it needs
  walks it again without end.  A rule that reads only the last stretch
  cannot tell "useless" from "not yet".
- **Now.**  The room is one entry for every fork of the regex at every
  place of the buffer: what a search needs whose registers never change,
  so that such a search forgets nothing, whatever the stretch looked
  like.  Beyond that the registers have changed, and the rule above
  decides: doubled if it pays, emptied if not.  No constant of its own.
- Measured on 347 stress cases (on the build with this change alone),
  instructions and the largest peak:

| | instructions | peak |
|---|---|---|
| never emptied | 22.05 G | 60 MB |
| n24 (a million) | 26.18 G | 57 MB |
| the room | 21.60 G | 5.8 MB |
| a quarter of the room / four times | 21.61 G / 21.78 G | 3.5 MB / 19 MB |
| four paths asked for an entry / a path for four entries | 21.59 G / 22.04 G | 8.8 MB / 60 MB |
| a 64th of the room | does not end (the case above) | |

  Time is level from a quarter to four times; the peak follows the room,
  as it should.  The cliff is there, a factor of 16 below the quarter.
- The blow-up of section 14 (`local-data/patches/blowup*`, hold spaces
  of 0.7 to 179 kB): 19.6 M, 22.8 M, 52.5 M, 153.3 M instructions and
  1.5 to 5.1 MB (n24: 19.5, 23.7, 55.7, 165.2 M and the same memory;
  GNU 21.9 to 589 M and 2.6 to 60 MB).  It does not reach the memory at
  all any more: the keys of section 14 keep it small.

### What the stress showed against GNU sed

`fuzz/stress.py` (it was a scratch file; it is in the repository now)
runs back-references under and behind loops on hold spaces of 2 to 800
records and prints, beside the sums, the worst single case against the
first binary.  Section 14 looked at the sums and at a limit of 5 s; by
the case n24 was up to 67 times GNU's instructions.  Four things:

- **A text behind a second loop.**  `^\(.*\)\n\(.*\n\)*{v -*\1|`: the
  first group has as many candidates as the buffer has lines, and for
  each the loop was walked to the end, since after `{v ` comes `-*` and
  only `{v ` was looked for.  `can_leave` now goes on through one more
  loop: the text of `\1` and the `|` must stand somewhere behind the
  first `{v `.  The place found is kept as the first one is, and a
  question from further back reads only what lies between (asked from
  the end down, as the ways out are tried, it was a pass over the buffer
  each time).  579 M to 56 M on the first case found.
- **The question is paid for in steps.**  A search without the memory is
  given a number of steps; a step that asks `can_leave` with 256 bytes
  to look for cost 600 instructions where a plain step costs 15 to 80,
  and the allowance bought forty times the work it was meant for.  What the question costs (the bytes copied, the bytes
  searched, 16 instructions to a step) is taken from the steps.
- **What one search learned is not the next one's.**  "Asked as often as
  the answer has been no" was kept from call to call: after a pattern
  space where the loop could be left a thousand times, the next one,
  where it cannot be left at all, was not asked.  The count starts with
  every search.  This is the 0.26 % of s8 that section 14 saved (11.85 G
  to 11.88 G).  Letting searches by after a row of first answers of yes
  was tried (1, 4 and 16 in a row for one let by): no gain on s8, where
  each of thousands of regexes has its own row; taken out.
- **The memory is taken up on the way.**  The search without the memory
  was given up when its steps ran out and started again with it.  Now it
  goes on: the memory is switched on where the search stands, what was
  walked before is neither in it nor asked of it, and the registers
  waiting on the trail get their names when the search comes back to
  them (`BT_NO_ID`).  And the steps are no longer 64 a byte: as many as
  there are nodes of the regex at places of the buffer, since a search
  that has made more has stood at one of them twice or changed its
  registers.  Debug builds with `SEDES_BT_MEMO` compare the search that
  has the memory from the first step with the one that takes it up.

| 523 cases, seeds 11 to 13 | instructions | worst case against GNU | largest peak |
|---|---|---|---|
| GNU sed 4.10 | 62.4 G | | 8.3 MB |
| n24 | 34.7 G | 44 times | 59.5 MB |
| n26 | 13.1 G | 2.7 times | 3.9 MB |
| a quarter of the steps / four times | 11.2 G / 20.3 G | 2.1 / 5.7 times | 3.9 MB |

The steps are not level: this stress is made of searches that need the
memory, and what they do before they have it is lost in proportion.  On
s8, all.tasks and `bench/` nothing moves from 4 a byte to 256 a byte (no
search there comes near).  With the memory from the first step every
search pays for it: `N;P;D` 479 M to 833 M, the back-reference row 5.6 G
to 16.2 G, s8 +4.4 %.  A regex that halves its own steps each time a
search of it took the memory up, and doubles them when one ended alone
late, was built and taken out: +0.4 to 0.8 % on the two rows for the
keeping, and nothing here runs one regex often enough to show a gain.

What is left of the worst case (2.7 times) is those steps, and the 764
candidates of the first group, each a search for 256 bytes.

`fuzz/leave.py` makes regexes of the shape `can_leave` reads (a group, a
loop around a group, a text, a second loop, a back-reference) on small
subjects.  Small subjects never use up their steps, so debug builds take
a number in `SEDES_BT_MEMO`: the memory is taken up after that many steps,
one more with every search, and the answer compared with the search that
had it from the first step.

### The heavy declaration of Init

`Array.extract_append_extract._proof_1_3` (Sedno's task line
`sedno-init/probe/to.b`, one process, `-u`, guard of 4 GB and 1,200 s,
nice 19, load 16 to 41):

| kernel | build | verdict | wall, user | instructions | peak |
|---|---|---|---|---|---|
| Sedno 4f2be2a (`b-s16/w/kernelf`) | n18 | none in 1,200 s | | | |
| the same | n24 | none in 1,200 s | | | |
| Sedno 853c6cc (named values that nothing reaches are dropped) | n18 | ACCEPT | 490 s, 476 s | 5,641.5 G | 164 MB |
| the same | n24 | ACCEPT | 433 s, 425 s; beside n26: 492 s, 458 s | 5,232.6 G; 5,234.0 G | 166 MB |
| the same | n26 | ACCEPT | beside n18: 452 s, 439 s; beside n24: 490 s, 457 s | 5,225.1 G; 5,226.6 G | 164 MB |

With the kernel it was asked for, the declaration does not end in 20
minutes on either build, as it did not in 15 before; the two cannot be
told apart there.  With the kernel of Sedno's main of last night (built
here from the same sixteenth of Init: `local-data/init/kb`; the task line
is the same byte for byte) it is accepted, and the builds can be
compared: n24 is 7.2 % fewer instructions than n18 and 8 % less time
beside it, n26 is n24 (-0.15 %).  The memory is Sedno's values, not
sedes': 164 to 166 MB on all three.  (The first run of n26 showed 170 MB:
its binary was written over while it ran.  On macOS a binary is replaced
by removing it first; `cp` over it also gets the next start killed.)
Sedno's main has since moved (the trigger of that sweep); that kernel was
not built.

### Found and left open

- (Found and closed in section 16.)  `s/end/END/` is 3.3 % over n8 (231.4 M, now 239.1 M), `/end/p` 3 %,
  a literal that never matches 1.7 %: section 13's, not looked for then
  (its table rounds to 10 M).  Not found in an hour without the sampler;
  the hot loop of `exec.rs` got its `Hot` array in that round.
- The sampler (`sample`) hangs on attach since this morning; `xctrace`
  was not tried.  Leaving parts out works for a count, not for cycles.
- A second budget-free start for searches that need the memory at once
  (the 2.7 times above) would need to know it before walking: the twin
  cannot say.

## 16. Sixth round 12-09 (morning): the literal rows taken back, a regex that is only text, and a twin that is asked while it tells

### The loss on literal starts (open item 1 of section 15)

`s/end/END/` was 3.3 % over the build of section 12 (n8), `/end/p` 3 %, a
miss 1.7 %, the plain copy 1.4 %.  The one commit between the two builds
is 1,600 lines, so there was nothing to bisect by commits; `sample` hangs
on attach here, but instruction sampling by `xctrace` works
(`local-data/xt/inst-sample.sh`, copied from Gruszka's; per function
only, the per-line shares skid).  The functions of n8 and n26 side by
side showed no single place: 40 instructions a line spread over five.
What they were, each found by taking it out and counting:

| what | instructions a line | now |
|---|---|---|
| the search for the literal start was a call (`starts`, since `exec_grown` shares it); in n8 it was part of the caller | 12 to 15 | its own small function again, `exec_pre`, which hands on to `exec_found` by a jump |
| two bound checks for every command (`pc < n`, then `hot[pc]`) | 3 | one: the cycle ends where `hot.get(pc)` has nothing |
| `Occ::changed` kept two counters, a 64-bit epoch and a 32-bit stamp | 3 | one 32-bit counter; the epoch is put together from it and a high half where it is read |
| the check whether `runs` has members due, every cycle | 3 | stays (it is what section 14 needs), paid for by the two above |
| the bytes after the first of the literal start were loaded into a register each (six of them, twelve registers saved at every call) | 8 | compared eight at a time: the buffer's eight bytes at the place, or its last eight moved down |

Where the search for the start is inlined matters in both directions:
inlined into `match_regex` it made every regex without a literal start
pay for the registers (`s/[aeiou]/_/g` +2.5 %); as a function of its own
that also holds the automaton's call it cost a miss 15 instructions.
The shape kept: `exec` is a test and a call, `exec_pre` is the search and
nothing else.

**A regex that is nothing but a text** (no group, no assertion, no
choice: `literal()` says the tree matches exactly the bytes it gave)
has its match where the text first stands: the leftmost place, and no
other length.  `exec_found` answers so without entering the automaton
(`all_lit`; debug builds ask the automaton too and compare).  This is the
commonest regex there is.

| row (200,000 lines; instructions, M) | n8 | n26 | n27 |
|---|---|---|---|
| `s/end/END/` | 231.1 | 238.5 | 205.0 (-11.3 % to n8) |
| `/end/p` | 190.4 | 196.2 | 169.4 (-11.0 %) |
| `/zzz/p` (all misses) | 120.6 | 123.9 | 120.1 (-0.4 %) |
| `s/zzzq/X/` | 162.8 | 165.2 | 161.8 (-0.6 %) |
| `p` | 102.6 | 104.0 | 102.6 |

All 20 rows of `bench/run.sh` are at or under n26 and at or under n8
(the least: `s///g` of a class -1.5 %, many commands -1.7 %).  s8 11.87 G
to 11.47 G (-3.3 %), all.tasks 80.85 G to 78.15 G (-3.3 %), both md5s as
required; `bench/long.sh` 13.32 G to 13.11 G.

What did not work: a search that learns which two bytes of a text tell
(memchr's packed pair with the pair chosen by the false stops counted):
built, and worth 3 % on the case below, where the search is already at
the speed of memory; taken out again.

### The twin of an anchored regex with a back-reference

Sedno's mark loop asks, for each name on a list, whether the hold space
has its record: `s/^-\([0-9][0-9]*\)\([^0-9][^X]*X\)\(.*\){v -\1|\([^}]*\)}/.../`
on a pattern space of megabytes, nine in ten a miss.  The backtracker
already looks for `{v -` with the digits of group 1 and `|` as one text
(`needle`, section 14), and its part is small.  The cost was the twin:
the regex with `.*` for `\1`, run by the automaton over the whole buffer
before every search, to say no (it never does here: some record is
always there) and to give the longest end (which is never the end of
the match).  86 % of the instructions of the loop.

A regex that can only match at the start of the buffer does not need
the twin for a place.  So its twin is asked while its answers are of
use (`run_bt_zero`): a no, or a longest end that the search then
reaches (which ends the search at the first match).  After an answer
that was neither, calls are made without it, twice as many after each
such answer (1, 3, 7, ...), the search then bounded by the end of the
buffer.  A search made without the twin that cost more than the twin's
pass would have (its steps at `BT_STEP` instructions, against the bytes
of the buffer and `BT_TWIN`, the 512 instructions of a twin's call
before its first byte) doubles the number of useless answers in a row
that are needed before the twin is left out again.  Debug builds run
the twin all the same and check that it has a match wherever the search
found one, and that no match ends after the twin's.

`BT_TWIN` at 128 and at 2,048: the same on every row to four digits.  At
0 the two-line `N;P;D` is not recognised (its search is five steps, more
instructions than its buffer has bytes), and nothing is gained there.

| | GNU sed | n27 | n28 |
|---|---|---|---|
| the mark loop on a saved pattern space of Sedno (3.2 MB, 278 names, 50 found; `local-data/gcm`) | 301.8 G, 61.2 G cycles, 18.7 s, 1,720 MB | 5,505 M, 1,174 M cycles, 0.36 s, 13.4 MB | 945 M, 168 M cycles, 0.05 s, 13.4 MB |
| a call of it | 1,086 M | 19.8 M | 3.4 M: one search for the text, at 0.2 cycles a byte |
| `N;P;D` with a back-reference (`bench/run.sh`) | 12.91 G | 476.2 M | 370.7 M (-22 %) |
| the back-reference row (not anchored: only the tables made in a function of their own) | 14.44 G | 5,571 M | 5,474 M (-1.7 %) |
| s8 / all.tasks | | 11.49 G / 78.18 G | 11.46 G / 78.04 G |
| the blow-up repro, four sizes | | 19.7 / 22.9 / 52.3 / 152.8 M | 19.4 / 22.4 / 49.9 / 144.0 M |

The heavy declaration of Init of section 15
(`Array.extract_append_extract._proof_1_3`, kernel of Sedno 853c6cc, one
process under guard, the two builds side by side): n27 ACCEPT in 5,177.1 G
instructions, 406.9 s, 172 MB; n28 ACCEPT in 3,334.0 G, 272.8 s, 171 MB
(-35.6 % instructions, -33 % wall; the same verdict line).  n26 was
5,226 G.

The other rows of `bench/run.sh` are within 0.05 % of n27 by the least
of seven runs (the least of three moves by 0.3 % on this machine under
load: `copy` read 103.1 and 102.6 for the same binary).

### The gate of this round

`cargo test` release and debug (179 cases, 18 of them new: texts of one
to nine bytes at the end of buffers long and short, anchored
back-references over runs of lines that match and do not, the mark loop
in small).  Fuzz on fresh seeds, one process at a time: n27 `re` 20 k,
`grow` 6 k, `look` 4 k, `leave` 6 k; n28, which holds both steps, all of
it: `re` 20 k, `cmd` 15 k, `run` 8 k, `grow` 6 k, `look` 4 k, `leave` 6 k,
the debug build `re` 4 k + 3 k, `look` 1 k, `leave` 2.5 k, and `leave` on
inputs of up to 40 lines (`LINES=40`: one regex asked many times in a
process, which is what the twin's rule needs) 4 k release and 2.5 k
debug.  DIFF 0, with one remark: the debug build with its second search
(`SEDES_BT_MEMO`) ran out of the fuzzer's 10 s on two of the long inputs,
as the debug build of n26 does on the same two; with `TMO=240` it
answers as GNU sed does.  `fuzz/stress.py` on three seeds, 458 cases:
GNU 55.4 G, n26 11.68 G, n27 11.65 G, n28 11.65 G (two of the three seeds
0.1 to 0.2 % over n27, the third 0.3 % under), the worst case 2.5 times
GNU, DIFF 0.

### Open after this round

- The twin of a regex that is not anchored is still run before every
  search: there it gives the place.  The back-reference row is the
  slowest of `bench/run.sh` against GNU (2.6 times).
- A search for a text in megabytes is at the speed of memory; a mark
  loop that asks 278 times walks 0.9 GB.  That is the script's to
  change, not the engine's.
- `xctrace` samples by instructions here (`local-data/xt`); `sample`
  still hangs.

## 17. Seventh round 12-09 (afternoon): back-references that are not anchored

Open after section 16: the twin of a regex that is not anchored ran
before every search, and the back-reference row of `bench/run.sh`
(`s/([a-z])\1/<&>/g`) was the slowest against GNU sed, 2.6 times.
Sampled (n28, 5,474 M): the twin 35 %, the search 31 %, the registers
closed and saved 15 %, the loop around them 7 %.  A line of the input
has 50 places a match of the twin begins at, and the loop asked the
twin once for every one of them.

Five things, each general, each stated on regexes and buffers only.

### The bytes that stand twice (`rep`, `find_repeat`)

A group of a fixed length, at the top of the regex, and later a
back-reference to it with everything between them of a fixed length:
every match has the group's bytes again at that distance.  `repeat_of`
reads this off the tree when the engine is made (one walk, no
allocation; the first back-reference of the sequence decides; a group
inside a repetition or an alternation, an optional group, a group whose
number stands again deeper, case-insensitive regexes: not taken).  It
gives the distance, the length and, where everything before the group is
of a fixed length too, that length.

`find_repeat` looks for the first place where the bytes stand twice,
eight places at a time (the buffer against itself shifted by the
distance; a byte of zero in the difference is a candidate).  None: no
match, and neither the twin nor the search is run.  With the length
before the group known, the place is where a match must begin, and the
search starts there; the twin is then one of two ways (below).  Debug
builds run the search without it on every "no" and compare.

### One pass for all starts (`starts_all`, `cand`)

For a group of any length the twin stays the way to find a start.  What
was wrong was asking it again from the next byte after every search
that failed: on `([a-z]+) \1` it answers "here" 50 times a line.  The
automaton that the twin already has for going backward from the end of
a match is run once from the end of the buffer with a match allowed to
end at every place (`Back::all`): where it reaches the start of the
regex, a match of the twin begins.  One bit a place, kept with the
buffer's epoch, address and length, so a later call of the same `s///g`
on the same buffer reads the bits and asks nothing.  The places it
tells are exactly the twin's (debug builds ask the twin too, at every
one, and compare).

The pass reads the rest of the buffer, the twin's call reads as far as
its match: so the pass is made when the calls on this buffer have come
to `BT_PASS` = 4 times what the pass costs (a call counted as `BT_TWIN`
instructions, the pass as `BT_STEP` a byte and one `BT_TWIN`).  Where no
start is asked for after it, the pass is a loss, a quarter of what the
calls had cost by then at the most.  The count is two instructions a
search in the loop that every regex with a back-reference shares.

### With the twin or without, for a start already known (`Two`)

A start that the pass or the repeated bytes gave needs the twin for one
thing only, the longest end, which bounds the search.  Whether that is
worth the twin's call is measured.  `Two` keeps what a search cost when
last made with the twin and without it (in steps, the twin's call
counted as `BT_TWIN` and a quarter of a step a byte), takes the
cheaper, and sums the steps spent.  When they come to eight times what
the other way cost, the next search is measured as it is and the one
after is made the other way; every trial that changes nothing doubles
the distance to the next, up to `BT_SURE` = 6 doublings (a trial is
then 1/512 of what is spent).  The distance is counted in steps spent,
not in calls, so a change of buffers that makes the way taken dear
brings the next trial sooner.  In the steady state a search pays six
instructions for this.

The anchored regex keeps the rule of section 16.  `Two` was tried there
too and is not taken: s8 -0.17 %, all.tasks -0.23 %, the mark loop of
section 16 -12 % (944 to 826 M), but the two heaviest declarations of
Init +0.13 % and a lighter one +0.09 % (176.74 to 176.89 G, the runs
of one binary within 0.03 %).  Asked always, the twin costs that
declaration 18 % (208.6 G); never asked, the same +0.09 %.  So the old
rule asks it where it pays and `Two` does not: its price of a twin's
call (512 instructions and four a byte) is too high for a twin that
says no within a few bytes, and what a twin read is not known to its
caller.  Open.

### The state of the backtracker outside the engine

The engine of every regex carried the state of the backtracker, 300
bytes of it, though one regex in a hundred has a back-reference.  With
this round's 24 bytes more the engine went from 1,784 to 1,808 bytes,
and that alone was 3 MB of s8's peak (115 to 118 MB; measured with 24
bytes of padding in n28: the same 3 MB).  The state is now made with
the engine of a regex that has a back-reference, and only there
(`Engine::bt`, reached without a check).  The peak is under n28's.

### Registers put back, not set anew (`rewind`)

Every search began by writing -1 into all registers, two calls of
`memset`.  A search that finds nothing has put most of them back
itself; what is left is on its trail.  `rewind` takes that back (debug
builds check that all are -1), and the loop no longer sets them.  This
is what pays for the count above: the rows that gain nothing from the
pass are under n28, not over it.

### Measured (M instructions unless said; least of 3 or 5; under load)

| | GNU sed | n28 | n29 |
|---|---|---|---|
| `s/([a-z])\1/<&>/g` (the row of `bench/run.sh`) | 14,165 | 5,474; 1,052 M cycles, 0.32 s | **558**; 146 M cycles, 0.04 s |
| `s/\(..\)\1/<&>/g` | 15,943 | 9,305 | 246 |
| `s/\(.\).\1/<&>/g` | 22,540 | 8,785 | 793 |
| `s/\(.\)\(.\)\2\1/<&>/g` | 23,089 | 11,850 | 514 |
| `s/[0-9]+: ([a-z])\1/<&>/` (only "is there such a place") | 2,886 | 1,156 | 1,075 |
| `s/([a-z]+) \1/<&>/g` (new row of `bench/run.sh`) | 18,337 | 8,786; 1,797 M cycles, 0.55 s | **6,719**; 1,358 M cycles, 0.41 s |
| `/\([a-z]\)[^ ]* \1/p` | 10,490 | 3,807 | 3,418 |
| `/\(...\).*\1/p` | 153,297 | 36,090; 6,444 M cycles, 1.95 s | 32,957; 6,081 M cycles, 1.88 s |
| `s/\([a-z]*\)x\1/<&>/` (five starts a line: no pass) | 9,609 | 987.8; 259 M cycles, 0.08 s | 981.1; 263 M cycles, 0.08 s (see below) |
| `N;P;D` with a back-reference | 12,900 | 371.9; 101.8 M cycles | 371.5; 102.5 M cycles |
| `bench/long.sh` | 275.7 G | 13.07 G, 1.04 s | 11.56 G, 0.91 s |
| the mark loop of section 16 (`-z`, 3.2 MB, 278 names) | 301.8 G | 944; 169 M cycles, 13.4 MB | 944; 169 M cycles, 13.4 MB |
| s8 | 120.7 G | 11,450; 4,387 M cycles, 1.33 s, 112 to 116 MB | 11,450; 4,382 M cycles, 1.33 s, **107.5 to 110 MB** |
| all.tasks | 923.4 G | 78,005; 29,960 M cycles, 9.0 s, 160 to 162 MB | 77,968; 29,973 M cycles, 9.0 s, **153.5 to 155 MB** |
| look-up in a megabyte of hold, the blow-up repro, `bench/inner.sh`, start-up | | | as n28 (0.0 to 0.2 % either way) |

The row with five starts a line has 0.7 % fewer instructions and 1.2
to 1.8 % more cycles than n28 in this build (four comparisons in
turn, 9 to 11 runs each).  The build before the last change, with the
same code on this row's path, ties (260.3 against 260.1 M), and 16
bytes more in the backtracker's state change nothing: where the
functions lie, not what they do.  Wall the same.

The other 19 rows of `bench/run.sh`: within 0.1 % of n28 either way
(least of 3; the four closest rows least of 7).  Against GNU sed the
back-reference row is now 24 times, and the slowest row is the new
one, a word twice, at 2.8 times; then `unanchored span` at 3.2.

The constants at a quarter and at four times (M instructions):

| | `one` | `word` | `later` | `star` | `far` | `prefix` | `N;P;D` |
|---|---|---|---|---|---|---|---|
| as built | 558 | 6,723 | 3,417 | 982 | 32,957 | 1,077 | 372.4 |
| `BT_SURE` 2 | 559 | 6,733 | 3,420 | 981 | 33,006 | 1,077 | 371.6 |
| `BT_SURE` 10 | 560 | 6,720 | 3,418 | 981 | 32,951 | 1,075 | 371.1 |
| `BT_PASS` 1 | 558 | 6,193 | 3,270 | 1,046 | 32,310 | 1,176 | 370.9 |
| `BT_PASS` 16 | 558 | 8,326 | 3,715 | 976 | 34,886 | 1,076 | 371.5 |
| `BT_TWIN` 128 | 558 | 8,085 | 3,675 | 979 | 34,520 | 1,075 | 370.9 |
| `BT_TWIN` 2,048 | 558 | 6,377 | 3,327 | 1,005 | 32,524 | 1,103 | 371.1 |

(The mark loop and s8 do not move with any of them: 945 to 948 M and
11.46 to 11.49 G under load, as built 948 and 11.47.)

`BT_SURE` moves nothing.  `BT_PASS` and `BT_TWIN` set how soon the pass
is made, and trade the rows with many starts a buffer (`word`, `far`)
against those with few (`star`, `prefix`): no cliff either way, and
at 4 and 512 no row is over n28.  The lines of the bench input are 60
bytes; on a longer buffer the pass is made after a smaller part of it.

### The two heaviest declarations of Init, on Sedno 05b36d7

`_proof_1_1` and `_proof_1_3` of `Array.extract_append_extract`, the
kernel put together from `sedno-v2` main as `sedno-export check` does
(`sedno-hunt/gc2/mkk.sh`; main and the candidate `src5` have the same
kernel sources), nodes of a 16th of Init:

| | n28 | n29 |
|---|---|---|
| `_proof_1_3` | ACCEPT; 1,993.9, 1,994.6 and 1,998.5 G; 177 to 213 s; 156 to 165 MB | ACCEPT, the same output; 1,994.6 G; 200 s (load 10 to 14); 168 MB |
| `_proof_1_1` | ACCEPT; 4,585.1 and 4,585.6 G; 427 and 450 s; 166 and 172 MB | ACCEPT, the same output; 4,586.1 G; 470 s (load 10 to 14); 164 MB |
| `Nat.two_pow_succ_sub_succ_div_two._proof_1_1` (in turn, 2 and 5 runs) | 176.73 to 176.77 G; 171 to 174 MB | 176.72 and 176.73 G; 168 and 169 MB |

Nothing of this round is met in these runs: their one regex with a
back-reference that costs is anchored, and its rule is section 16's.

Which regexes are on top (the build with `--features prof`; ticks of
41.7 ns; the regexes are 62 % of the run, the rest is the commands
around them):

| share of regex time, `_1_3` / `_1_1` | regex | what it is |
|---|---|---|
| 27.3 % / 30.3 % | `{[vxT] [^}]*}` | one `s///g`: 913 M and 1,974 M matches, 0 to 1 tick each, 21 kB offered a call.  Open item 4: the cost is the entry and exit of the engine a match, not the search. |
| 8.5 % / 7.4 % | `^-\([0-9][0-9]*\)...\(.*\){v -.*\|...}` | not the engine's twin: an address that Sedno's `gate.sed` puts in front of every rule with a back-reference, the rule's regex with `.*` for `\1` (a guard for GNU sed's backtracker).  1.69 M and 4.08 M calls, every one a hit, 151 ticks each on 43 kB; the rule behind it costs 58. |
| 4.6 + 2.9 + 2.2 % / 4.5 + 2.9 + 2.1 % | the three regexes that take the cycle's pattern space apart (`^\(a*\)\([^X]*X\)\n...\(~.*\)$` and two more) | 9,439 and 25,351 calls, 7,400 to 15,400 ticks each on 35 to 72 kB: groups over tens of kilobytes, read by the pass backward and the walk (the forward walk gives up on all of them: `nowalk`). |
| 3.2 % / 2.9 % | the mark rule itself (`{v -\1\|`) | 58 and 53 ticks a call (section 16: 621 to 15,310 before) |
| 1.7 % / 1.8 % | `~[^;]*;[^;]*;[^;]*;[^;]*;` | 16 M and 40 M calls, 3 ticks |
| 6.7 % / 6.1 % together | `{T [[$]:[0-9]*NN[^0-9]`, 98 regexes | a table looked up in 22 kB, 70 to 140 ticks a call |

By class: regexes without groups that start with neither `^` nor `~`
39 % (the first row is most of it), anchored with groups and slow
(over 50 ticks a call) 14 to 15 %, the dispatch regexes starting with
`~` 22 % in 380 M to 890 M calls of 1 to 4 ticks.

The second row is Sedno's to change, or sedes': an address whose regex
the command's own regex implies need not be asked (if it fails, the
command does nothing), unless an empty regex later reads "the last
regex".  The same kernel put together without the gates
(`local-data/init/mkk-nogate.sh`), on a build of this round: `_proof_1_3`
1,997.5 to 1,865.8 G (-6.6 %), `_proof_1_1` 4,591.4 to 4,310.2 G
(-6.1 %), the verdicts and the outputs the same.

### The gate of this round

`cargo test`, 201 cases (22 new: back-references at a fixed distance,
many starts on one buffer), in release, debug and debug with the
memory from the third step.  A new fuzzer, `fuzz/twice.py`: regexes
with a back-reference that is not anchored, on lines with many starts,
`s///g` and addresses: 18,000 cases (4,000 on the debug build, whose
checks ask the twin at every start the pass told and search without
the repeated bytes on every "no"; 2,000 with the memory compared).
The whole of `local-data/gate3.sh` on the final binary, fresh seeds
10800 to 10811: `re` 20 k, `grow` 6 k, `look` 4 k, `leave` 6 k, `cmd`
15 k, `run` 8 k, the debug build `re` 4 k and 3 k, `look` 1 k, `leave`
2.5 k, and `leave` on 40 lines 4 k and 2.5 k.  94,500 cases, DIFF 0.
Both md5s as required.

One flag on a build before the final one (`grow`, seed 10401): sedes
alone over the fuzzer's 10 s on a case that takes it 0.12 s (GNU sed
0.12 s; 150 runs of it the same output and time), while three heavy
runs and a build shared the machine.  The seed again on the final
binary: DIFF 0.  The builds of this round before the final one ran
another 150 k cases, DIFF 0 but for that flag.

`fuzz/stress.py`, 150 shapes on each of three seeds (387 run, the
rest refused), GNU sed, n28, n29: DIFF 0; the sums 41.71 G, 11.086 G
and 11.087 G; the worst case against GNU sed 3.27 times on both.

### `-u` on a pipe (asked after one worker of Sedno stood still)

A run of Sedno's workers (one `sed -u` each, a line in over a FIFO, a
verdict out over another) had one sedes at 0 % CPU with its verdict
not written.  What sedes does there: with `-u` and an input that
cannot seek it reads a byte at a time, so never past the line; every
write is flushed; it looks ahead (one byte) only where GNU sed does,
at `$`, `n` and `N`.  `fuzz/pipe.py`: 44 scripts under four sets of
options, five lines handed over one at a time, the last without its
newline: what GNU sed and sedes have written before each next line is
the same in all 176.  `fuzz/fifo.py`: the workers' protocol over two
FIFOs, 60,000 round trips with lines of 1 byte to 200 kB, n28, n29 and
GNU sed: none stood still.  The check stage of a 1/16 of Init with the
driver of Sedno f5ca9a6 and n28, four workers, six times: 4,194
verdicts each, none late; the task alone and after each of eleven
others in one process: a verdict in 2 s.  Not reproduced.  The kernel
has a `D` that no test for a newline guards (in `:split`), and a `D`
on a pattern space without one reads the next line and prints
nothing, in any sed: a sed that then waits at 0 % CPU.

### Open after this round

- A back-reference to a group of any length still pays a search at
  every start of the twin: `([a-z]+) \1` is 2.8 times GNU sed.  The
  search itself (30 steps a start here) is what is left.
- The three splitters of the cycle and the one `s///g` of two thousand
  million matches are 40 % of the regex time of the heaviest
  declarations: the captures of an anchored regex over tens of
  kilobytes, and the entry and exit of the engine a match.
- An address implied by its command's regex (above).

## 18. Eighth round 12-09 (evening): a regex that is one sequence

Open after section 17: one `s///g` whose regex is a byte, a set, a
repetition of a set and a byte (`{[vxT] [^}]*}`), 226 million matches in
the heaviest declaration, each one an entry and an exit of the engine;
three anchored regexes that take a pattern space of 30 to 72 kB apart
into groups, each a walk of the automaton over all of it and a second
walk for the groups; and addresses that say what the command's own
regex says again.  Profiled on Sedno f5ca9a6 (the kernel for a 1/16 of
Init, `_proof_1_3`, n29): 1,053 G instructions, the `s///g` 13.5 % of
the regex time, the three splitters 9.8 %, an address before an `s`
that implies it 4.3 %.

None of the three needs an automaton.  A regex that is bytes, sets of
bytes and repetitions of a set, one after the other, with groups around
runs of them, `^` in front and `$` behind, is a *sequence*
(`src/regex/seq.rs`, 740 lines), and a match of it from a given place
is read off the buffer left to right, every repetition taking all it
can.  What it is, is told from the tree of the regex when the automata
are built; nothing looks at the text of a pattern or at who asks.

### Decided and greedy

A sequence is *decided* when no repetition can take a byte that what
follows it could begin with: the next element is a byte or a set that
shares nothing with the repetition's set, or the regex ends there.
Then a repetition in a match takes exactly its run; an attempt from a
place is the only match there, and its failure says that no match
begins there.  The leftmost place whose attempt succeeds is gnulib's
match and the groups are where the elements meet: no second pass.

A sequence that is not decided is *greedy* and is taken only when it
ends in `$`: a repetition may be followed by a byte of its own set
(`^\(.*\);\([^;]*\)$`) or by another repetition.  It takes its run and
gives back to the last place where the next element stands (`TrimByte`,
`TrimClass`); when the attempt fails later it gives back to the place
before, from the last such repetition to the first, which is the order
of gnulib's paths.  The first path that comes to the end of the buffer
is the match.  The giving back is bounded (`SEQ_FUEL` 32 returns,
`SEQ_DEPTH` 8 repetitions); past that the answer is "not known" and
the automaton is asked.  A greedy sequence never says "no" by itself
where another path might have matched.

"Never": when the first repetition of an attempt ran to the end of the
buffer and the next element needs a byte, no later place can match
either, and the search ends (the quadratic case of `a[a-z]*,` on a line
of `a`s).

### Where a sequence is tried

1. *Anchored* (`^` in front): one attempt at the start, before the
   automaton, in every mode (yes/no, the span, the groups).  On a
   pattern space that only grew (section 13) once an epoch, and after
   its "no" the automaton is not asked for that epoch.
2. *With a literal start* of two bytes or more: the places the start
   stands at are those the search for it gives (`starts`); the sequence
   is tried at each.
3. *With one byte in front*: the places that byte stands at, by the
   table of occurrences the buffer already has (`Occ`).
4. *The loop of `s///g`* (`Exec::subst_fused`): after the first match
   of a substitution, which comes the usual way, the matches that
   follow are found and written in one loop.  The next place is the
   next occurrence of the first byte (eight bytes at a time for the
   first 16, then memchr), the attempt runs in place, the text between
   matches and the replacement (`&`, groups, text) go straight to the
   output buffer.  Count (`s///3g`), `p`, `w`, `I` and `M` are what
   they were; the `t` flag is set by the same line as before; an empty
   match cannot be (a sequence taken here begins with a byte).

### When the sequence is the worse of the two

Places that begin like a match and are none cost the sequence a new
start each; the automaton passes them in its stride.  So a sequence
that is not anchored keeps a balance for its regex, over all searches:
the bytes read at places that were no match (and `SEQ_CAND` 2 for
going to the place) against the bytes of buffer passed.  When what was
read in vain is more than what was passed and `SEQ_SLACK` (64), the
search gives up and the automaton goes on from the place the sequence
came to (nothing passed is read again: no match begins before it).
The regex then waits, 1, 3, 7, ... calls, and each later try ends at
its first place that is no match until matches have paid the balance
back.  A waiting regex costs a load and a compare a call.

The first rule tried counted every search apart and forgot at each
give-up: on lines shorter than the slack a regex at the break-even
went to the sequence and back every line (`s/ [a-z]*,/<&>/g` on lines
of words, 4.4 % over the build before; a literal start that stands at
every byte, `aaaaaa[bc]`, 82 % over).  With one balance a regex is on
one side or the other.

### An address that the command's regex implies

`/A/s/B/.../` where every match of B is a match of A at the same place
(`Regex::implies`: the same tree but that a set of A may be wider and
`.*` or a repetition of a set may stand where B has a back-reference
to a group of bytes of that set).  The command does nothing where B
does not match, so "selected" without asking A is always right.  What
A leaves behind besides is the "last regex", which an empty regex
reads: the address is marked only where no empty regex can be come to
from the command before another regex is asked (`last_unread`, a walk
over the ways of the script).

Not asking pays where A says yes, and costs where A would have said
no more cheaply than B does (A of `^-[0-9]` before a B of 60 bytes with
a back-reference).  So the interpreter asks A, and every yes doubles
the number of times A is then not asked (to 63); after 63 noes one
after the other the command is run as written, with no counter on the
path, and comes back after 63 yeses.  Dropping the address for good
was the first build: 34 % over on a file where it says no on every
line.

### What turned on the compiler

Twice a build lost 35 instructions a cycle on every row, `p;d`
included: `execute_program` had stopped being inlined into `run`
after a change of a few lines in `do_subst`.  Both are now
`#[inline(always)]`.

### Measured

Instructions, cycles, wall, peak footprint; n29 and n30 in turn under
`guard` and `nice`, load 1.8 to 2.5, the run of least cycles of 2
(declarations) or 3; `local-data/ab.sh`.  (Measured on the build
before a last change of comments, n31c; n30 retires the same
instructions on s8, all.tasks and `_proof_1_3`, 820.3 G.)

| | n29 | n30 | |
|---|---|---|---|
| `_proof_1_3`, 1/16 of Init, Sedno f5ca9a6 | 1,052.8 G, 341.6 G cycles, 100.6 s, 163 MB | 820.3 G, 265.2 G, 78.0 s, 161 MB | −22.1 % instructions, −22.4 % cycles |
| `Nat.two_pow...`, the same kernel | 105.7 G, 36.2 G, 10.65 s, 159 MB | 86.4 G, 29.1 G, 8.56 s, 157 MB | −18.3 %, −19.7 % |
| `_proof_1_1`, the same kernel | 2,515.5 G, 825.0 G, 242.9 s, 165 MB | 1,991.7 G, 645.7 G, 190.1 s, 163 MB | −20.8 %, −21.7 % |
| s8 | 11.447 G, 4.27 G, 1.23 s, 102 MB | 10.234 G, 3.55 G, 1.02 s, 98 MB | −10.6 %, −16.8 % |
| all.tasks | 77.95 G, 29.16 G, 8.39 s, 148 MB | 68.78 G, 23.88 G, 6.92 s, 138 MB | −11.8 %, −18.1 % |
| `N;P;D` with a back-reference | 386 M, 104 M | 387 M, 106 M | the same |
| the mark loop, 3.2 MB | 946 M, 165 M, 12.8 MB | 945 M, 165 M, 12.8 MB | the same |
| look-up in a megabyte of hold space | 12.81 G, 2.67 G | 12.79 G, 2.67 G | the same |

The regex time of `_proof_1_3` by the profile build: 1,819 M ticks to
1,066 M.

`bench/run.sh` and the rows beside it, M instructions, least of 3
(`local-data/rows.sh`, `rows2.sh`, `br.sh`):

| | n29 | n30 | |
|---|---|---|---|
| groups | 438.6 | 304.2 | −30.6 % |
| hold space join | 221.5 | 159.9 | −27.8 % |
| long fields: the third | 96.3 | 74.9 | −22.2 % |
| long fields: swap two | 123.3 | 106.0 | −14.0 % |
| anchored s | 172.6 | 165.8 | −3.9 % |
| many commands | 1,087.2 | 1,051.0 | −3.3 % |
| long fields: s///g, delete the tail | 332.0, 162.8 | 326.2, 160.3 | −1.7 %, −1.5 % |
| the other 12 rows of `bench/run.sh` | | | −0.1 to +0.6 % (`literal s` 204.7 to 206.0, `address regex, .*` +0.5 %, `s///g class` and `loop t` +0.4 %) |
| the 9 rows with back-references (`br.sh`) | | | 0.0 to +0.5 % |
| records `{k text}`: `s/{[vxT] [^}]*}//g`, with `<&>`, with two groups | 468.1, 569.2, 871.2 | 188.6, 293.0, 417.0 | −59.7 %, −48.5 %, −52.1 % |
| records: the fifth match; as an address | 69.4, 104.1 | 62.5, 93.4 | −9.9 %, −10.3 % |
| long fields: `^\([^;]*\);\([^;]*\);\([^;]*\);.*$` | 3,037 | 93.7 | 32 times fewer |
| long fields: `^\(.*\);\([^;]*\);\(.*\)$` | 3,048 | 82.7 | 37 times |
| long fields: `^\(.*\);\(.*\);\(.*\);$` | 334.3 | 106.0 | −68.3 % |
| words: `/: [a-z]* [a-z]*,/p`; `s/, [a-z]* end$/!/` | 246.7, 212.1 | 228.6, 197.9 | −7.3 %, −6.7 % |
| an implied address that says yes on every line | 210.7 | 195.4 | −7.3 % |
| an implied address that says no on every line | 135.6 | 136.3 | +0.5 % |
| a start at every byte: `a[a-z][a-z]b`, `aaaaaa[bc]`, `aa*c` | 677.6, 663.2, 149.2 | 680.6, 665.6, 149.5 | +0.4 %, +0.4 %, +0.2 % |
| words: `s/ [a-z]*,/<&>/g` | 530.3 | 539.9 | +1.8 % |
| `bench/long.sh`; `bench/inner.sh` all, five | 11.55 G; 599.3, 351.4 | 11.36 G; 602.0, 353.0 | −1.6 %; +0.5 %, +0.5 % |
| the blow-up repro, 0.7 to 179 kB | 19.2, 22.3, 49.7, 143.8; 6.2 MB | 19.0, 22.2, 49.4, 144.4; 5.8 MB | the same |

The losses: the regex of the words row is at the break-even of the
rule (a place every seven bytes that reads seven bytes and fails, and a
match in one of ten), it waits, and a waiting regex pays its counter at
every call, 24 instructions of 1,390.  The rows of +0.2 to +0.6 % have
no sequence in them: one test more on the way to the automaton
(`seq_modes`) and in `do_subst`.

New rows in `bench/run.sh` (25 now), against GNU sed 4.10: long fields
with three groups 30.51 G against 0.11 G; the last two fields, greedy,
49.29 G against 0.09 G; records `s///g` 1.87 G against 0.21 G, with
groups 11.62 G against 0.45 G.

**A change of regime.**  The balance is kept whole: a regex that has
passed 9.6 MB of matches and then meets 9.7 MB of places that read a
hundred bytes each and fail (`s/a[a-z]*,/X/g`, lines of `ab, ` and
then lines of words of a hundred `a`) reads in vain until the credit
is gone: 721 M where the two halves apart take 526 M and 117 M (n29:
1,285 M).  With no credit carried it is 626 M, and one bad line after
every ten good ones 632 M instead of 715 M; but s8 is then 10.32 G
(+0.8 %) and all.tasks +0.7 %, with the credit cut at 1,024 bytes or
fading by a sixteenth a search +0.6 %: there short buffers of both
kinds come mixed, and a regex that gives up waits.  Kept whole.  (The lines of long words alone: 117.1 M, n29 116.9 M.)

### The constants at a quarter and at four times

Each built from a copy of the tree (`local-data/const3.sh`,
`const4.sh`); the 21 rows of `rows2.sh`, s8 and `Nat.two_pow...`.

| constant | a quarter | four times |
|---|---|---|
| `SEQ_DEBT` 1 byte read in vain a byte passed | rows ±0.4 %; s8 +0.5 %, the declaration +0.1 % | words `s///g` −3.1 %, the rows ending in `$` −1 %, others ±0.6 %; s8 −0.1 %, the declaration −0.3 % |
| `SEQ_SLACK` 64 | rows ±0.3 %; s8 +0.4 % | rows ±0.1 %; s8 0.0 %, the declaration −0.2 % |
| `SEQ_CAND` 2 (0 and 8) | words −3.8 %, others ±0.6 %; s8 0.0 % | all ±0.1 % |
| `SEQ_FUEL` 32 | all ±0.1 % | all ±0.1 % |
| `SEQ_DEPTH` 8 (2 and 32) | a regex with three such repetitions goes to the automaton: that row 106 to 335, the declaration +2.7 % | the greedy rows +1.5 % |
| `NEAR` 2 words (1 and 8; 0: records +4 %) | records −0.4 to −1.1 %; s8 −0.1 % | anchored split +2.6 %, greedy +1.0 %; s8 +0.4 %, the declaration +0.4 % |
| `IMPLIED_MOST` 63 | rows ±0.4 %; s8 +0.2 %, the declaration +0.1 % | rows ±0.3 %; s8 −0.1 % |
| `LAST_WAYS` 4,096 | all ±0.1 % | all ±0.1 % |

Two were moved by this table.  `SEQ_CAND` was 8: at 32 the records
rows fell back to the automaton (188 to 476), so it is 2, where 0 and
8 change nothing.  And the bytes of a literal start count as read at
every place tried (they were left out): with them out, `SEQ_DEBT` at
four times lost 10.7 % on `aaaaaa[bc]`.

### The gate of this round

`cargo test`, 243 cases (42 new: the loop of `s///g` with every flag,
anchored and greedy sequences, a literal start, implied addresses over
runs of lines of both kinds, sequences that give up and are tried
again), release and debug.  The debug build asks the automaton at
every match the loop makes and at its end, at every answer of a
sequence, and after a give-up from both places.  A new fuzzer,
`fuzz/seq.py`: sequences and regexes one step away from one, under `s`
with every flag, loops, `N;P;D`, and commands with an address their
regex implies.

`local-data/gate4.sh` on the final binary, fresh seeds 11300 to 11322:
`re` 20 k, `grow` 6 k, `look` 4 k, `leave` 6 k, `cmd` 15 k, `run` 8 k,
`seq` 8 k, `twice` 4 k, `leave` on 40 lines 4 k; the debug build `re`
4 k and 3 k, `look` 1 k, `leave` 2.5 k and 2.5 k, `seq` 3 k.  91,000
cases; no output differs.  Two flags, both the debug build over the
fuzzer's 20 s on a regex with a back-reference, both the same on n29:

- `seq` 11320: `/.\([ab]*\)[0-9]*\(.*\)[^}]*\(.*\)$/s/.\([ab]*\)[0-9]*\(.*\)[^}]*\2$/X/g`
  on a line of 2.2 kB: debug 34 s (n29 debug 35 s), release 3.5 s
  (n29 3.5 s), GNU sed 0.83 s; the output the same.
- `look` 11306 (debug, the memory from the fifth step):
  `s/^\(.*\) .*\n.*{v \1|/\1/g` after `G;G;x`, 42 lines.  Release, n29
  and n30 alike: 28.6 M instructions on the first 5 lines, 1,386 M on
  20, 24,180 M on 30, and no end in five minutes on all 42, where GNU
  sed takes 0.8 s (11,150 M).  Not of this round, and not seen by the
  gates before it; kept in `local-data/fuzz-slow-look11306.*`.

Both md5s as required.  `fuzz/stress.py`, 150 shapes on each of three
seeds, GNU sed, n29, n30: no difference; the sums 119.30 G, 10.876 G
and 10.877 G; the worst case against GNU sed 2.17 times on both.

The fuzzer itself: `seq.py` first ran every sed under a shell (to cap
an endless output at 4 MB), and its timeout killed the shell alone:
ten GNU seds in endless loops were left at 97 % of a core each for
twenty minutes.  Every run is now a process group that is killed
whole, and the replacements that double the pattern space are kept out
of loops.  No measurement of this section was taken in that time.

### Open after this round

- The words row, +1.8 %: a regex at the break-even pays for its
  waiting.  Taking the regex off the path while it waits needs a clock
  that the regex can see; the one of `runs` (section 12) is the
  candidate.
- The balance is kept whole (above): a change of regime costs what
  was won before.  A limit that does not cost the mixed case is not
  found.
- An implied address is told apart by structure only: `/x.*y/s/x[a]*y/`
  is seen, an address that is a different regex for the same language
  is not.
- The profile of `_proof_1_3` after this round: regex time 1,066 M
  ticks (1,819 M).  By its classes: regexes without groups that the
  automaton answers in its fast loop 33 %, regexes with groups 24 %,
  the slow path of regexes without groups 17 %, back-references 14 %.
- Back-references that the fuzzers of this round found slow, all the
  same on n29: the two flags of the gate above (one of them without
  an end in five minutes where GNU sed takes 0.8 s), and
  `\(.[^;]*\).*[^ab][ab]*\(.*\)x\2$` under `s///g` on a line of 3 kB,
  26 s against 2 s (`local-data/fuzz-slow-seq42.*`).  The first thing
  to look at next.


## 19. Ninth round 12-09 (night): back-references that blew up, and a profile by command

Open after section 18: three back-references that the fuzzers found
slow, the same on n29 and n30.  `s/^\(.*\) .*\n.*{v \1|/\1/g` after
`G;G;x` (`look` 11306): 24,170 M instructions on 30 lines where GNU
sed takes 108 M, and no end in five minutes on all 42 (GNU sed 11.1 G,
0.76 s).  `\(.[^;]*\).*[^ab][ab]*\(.*\)x\2$` under `s///g` on four lines
of 2 kB (`seq42`): 487 G, 27 s; GNU sed 25 G, 2.1 s.  And
`.\([ab]*\)[0-9]*\(.*\)[^}]*\2$` (`seq` 11320): 47 G, 3.6 s; GNU sed
13 G, 0.84 s.  Sampled, they are four things, none of them the search
itself.

### A memory emptied by marks that nothing asks for

`seq42`: of 58,168 times the memory was full, it was emptied 58,168
times, and the search began again from nothing each time: the paths
before the second group were walked again for every start, and the
search was cubic in the line.  What filled it: `leave_loop` marked
every way out it tried as seen (a fork at that place), one entry each,
and nothing ever asked for them: the cover of the loop (section 14)
already keeps a way out from being tried twice.  The one reader of
such a mark is the short way through a loop (a run under 32 bytes, at
the end of a run: section 13), and it can only stand at the last 32
places of a run.  So only those are marked, and they are not counted
against the room (`marks`): at most 32 for an entry of the cover, and
they go with it.  `seq42` 486,769 M to 47 M.

### Registers named when a fork asks, not when a group ends

The memory is keyed by the registers of the groups that a
back-reference reads (section 14), and every end of such a group
named them anew: a hash table look-up and, for registers not seen,
an allocation.  A group that ends right before its back-reference (the
`\(.*\)x\2` above, at every `x` the search tries) never comes to a fork
with those registers.  A group that opens or ends now leaves no number
(`BT_NO_ID`), and the number is asked for when a fork needs it
(`key_id`); the look-up of a key builds it in a buffer kept for that
(`ikey`), and only a new one is allocated.

### A searcher made once for a long text behind a loop

`look`: 94 % of the time was in making a `memmem` searcher, at every
round of the loop `.*` before `{v \1|`, for the same 200 bytes (the
text of the group).  A searcher for 32 bytes or more (`BT_KEEP`) is
kept for the next round; one for fewer is made as before (a searcher
for a few bytes is made in no time, and keeping it cost a compare and
a copy a call: 1.3 G of the 33 G of `/\(...\).*\1/p`).  The bytes such
a search reads past the first 256 (`BT_SCAN`) are taken from the
steps the search has left before it takes up its memory, as
`can_leave` does: a search that reads a megabyte at every fork is not
a short one.

### The text of a group that must stand again (`recurs`, `bt_again`)

What was left of `look` was its key: group 1 starts at 0 and can end
before every space of a buffer of 1.5 MB, 750,000 ends, and for each
the search walked ` .*\n.*{v ` to every place `{v ` and the text of
the group stand: the memory cannot help, every end is a new key.  GNU
sed meets the back-reference with the starts and ends of the group it
has seen and compares; the backtracker meets every end with the rest
of the regex.

But at the end of a group whose back-reference every way on must pass
(no way from the end of the group to the end of the regex without
one; a group in a repetition, or one a path can go round, is refused),
the text of the group must stand again, at least as many bytes on as
the shortest way to the back-reference takes.  Where it stands nowhere
further on, no way from here matches.  `bt_again` finds such ends when
the tables are made (the way to the back-reference must have a fork:
otherwise the search comes to it in a few steps by itself; not with
`I`, not where an empty round of an optional group puts registers
back).  `recurs` answers the question for all ends of one start at
once: one pass over the buffer from the start (the Z-function, then
its maximum from each place on) tells for every place the longest text
from the start that stands there or later.  The pass is made in a
search with the memory (a long one), for the start asked about
(`Z_ASKED` = 1), kept for that start in that call.  Debug builds compare its answers with a search for the text: the first
2,000 short texts of a process and every 61st after (every one made the
debug run of `fuzz/leave.py` 5 times slower, and one case of the gate
ran out of its 10 s).

In `look` the text of group 1 is a prefix of the buffer, and past its
first line it stands nowhere: of the 750,000 ends a handful are
walked.

### Measured

The cases are in `tests/slow/` (`tests/slow.rs`: the output as GNU
sed's and a bound of 2 × GNU sed's seconds + 0.5 s in release, 20 ×
in debug; `expect.py` writes the expectations).  Each failed on n30.

| | GNU sed 4.10 | n30 | n35 |
|---|---|---|---|
| `look` 11306, 30 lines | 108 M | 24,169 M, 2.2 s | 79 M |
| `look` 11306, 42 lines (1.5 MB) | 11,151 M, 0.76 s, 127 MB | no end in 5 min | 3,483 M, 0.26 s, 16 MB |
| `seq42` | 25,402 M, 2.2 s, 58 MB | 486,769 M, 27 s | 57 M, 0.00 s, 1.9 MB |
| `seq` 11320 | 12,983 M, 0.85 s, 8.7 MB | 47,330 M, 3.6 s | 440 M, 0.02 s, 3.2 MB |
| `end9201` (below) | 11,868 M, 0.77 s, 63 MB | 149,210 M, 7.9 s, 1.8 MB | 1,356 M, 0.08 s, 5.8 MB |

### A text that must end the buffer

The hunter of this round (`fuzz/slowref.py`: back-references to groups
of `.*` and other long runs, on buffers of many lines made by `G;G;x`,
`H;$!d;x`, `N;N` and `$!N;P;D`, the time against GNU sed's in CPU
seconds) found on seed 9201, after the above, one case far out:
`s/\(.*\)[^;]*[^ ]*[^ab]}.\1$/<&>/g` after `G;G;x`, 52 G
instructions, 6.2 s and 1.73 GB where GNU sed takes 11.9 G, 0.75 s and
62 MB.  The instructions and the memory grow four times with every
doubling of the buffer: every (start, end) of the group is a key, and
every key walks the middle.  `recurs` lets them through, for the text
of the group stands further on, nearly always.  But it must stand at
the end: the back-reference is followed by `$`.

Where a group has one back-reference and every way on from it comes
to the end of the buffer (`$` without `M`, `\'`) before it reads a
byte, `bt_again` marks the end of the group (`AGAIN_END`), and
`recurs` asks whether the text ends the buffer, from `lo` or later:
the Z-function of the same pass, before its maximum (`zr`, made only
for such a regex), says it at once.  52 G to 1.35 G, 1.73 GB to 5.3 MB.

### `leave_loop` out of `dfs`

The searcher kept for long texts made `leave_loop` too big to be
inlined into `dfs`, and `$!N;/^\(.*\)\n\1$/!P;D` took 1.5 % more
instructions (sampled: 9 % of them in `leave_loop` of its own).  The
keeping is now a cold function of its own (`kept_finder`), and the row
is as on n30.

### A profile by command (`sedes-prof`, `SEDES_CMDS=N`)

Beside the profile by regex, a build with `--features prof` run with
`SEDES_CMDS` set prints where the time went by command of the script:
the N heaviest commands (each with its line and text), a table by
kind of command and a table by label (the commands from one `:label`
to the next).  Each row splits its time into the chain (getting from
the command before to this one: the runs of section 13), the address,
and the command; the command of an `s` into the search (with the
number of calls), the loop of a fused `s///g` and the rest (building
the replacement, copies).  The clock is `mach_absolute_time`, read at
every command, so a run is ~8 % slower; the shares are what counts.

On Sedno a8d72e8 (kernel built as in `local-data/init`), the two
declarations of the brief:

| | `Nat.two_pow_succ_sub_succ_div_two._proof_1_1` | `_proof_1_3` |
|---|---|---|
| in commands / wall | 14.9 s / 16.3 s | 144.8 s / 156.5 s |
| `s` | 61.3 %: search 5.64 s (23.8 M calls), loop 1.19, rest 1.20, chain 0.75 | 66.6 %: search 59.6 s (210 M calls), loop 16.2, rest 11.1, chain 6.6 |
| `{` (a guarded block) | 27.8 %, of it addresses 2.95 s | 23.2 %, addresses 25.1 s |
| `b` | 7.5 % | 6.4 % |
| `t`, `g`, `G`, `y` | 2.8 % | 3.3 % |

The heaviest single command of `_proof_1_3` is `s/{[vxT] [^}]*}//g`
(the fused loop, 11 %), then the rule that marks with its gate
address (3.5 %), `s/\n[^…]*\([^…]*\)\n{U .*$/\1/` (2.7 %, 9,439 calls of
400 µs each: a search over the whole hold) and the counters
`s/9i\(0*\)~/i0\1~/` (1.7 %).  No command takes more than a ninth:
the time is the whole kernel, a regex at a time; reading lines and
printing are nothing.

### The hunt (`fuzz/slowref.py`), worst ratios of CPU time

Over cases where either sed took 20 ms or more; a timeout counts as
the whole timeout (10 s).

| seed | n30 | n35 |
|---|---|---|
| 9201 (1,500 cases, DIFF 0) | 19.0 ×, 10.8 ×, 10.7 × (8.3 s against 0.77 s), 8.8 × | 6.1 × (case 644, 0.13 s against 0.02 s), then 1.02 × |
| 9301 (2,000 cases, fresh, DIFF 0) | 12.0 ×, 7.6 × (18.7 s against 2.5 s), 5.6 ×, 4.9 × | 2.2 × (0.46 s against 0.21 s), 1.6 × (4.0 s against 2.5 s), then under 1 × |

### Constants at a quarter and four times

`Z_ASKED` 1 (2, 4, 8 measured): `look` 3,472 / 3,527 / 3,625 / 3,810 M,
`seq` 11320 602 / 691 / 869 / 1,178 M, `seq42` 56 M at all; the others
of the bench rows within ±0.5 %.  `BT_KEEP` 32 (8, 128): no row moves
past noise.  `BT_SCAN` 256 (64, 1,024): `look` 3,163 / 5,266 M against
3,470 M, the rest within ±0.5 %.  No cliff.

### No losses against n30

`local-data/ab.sh`, three rounds each, the least cycles (load 3.4 at
the start: a gate ran beside it, so cycles and wall are ±2 %):

| | n30 | n35 |
|---|---|---|
| `_proof_1_3` | 820.23 G, 264.5 G cycles, 78.2 s, 161.0 MB | 820.50 G, 262.4 G, 77.3 s, 160.9 MB |
| `Nat.two_pow` | 86.39 G, 28.98 G, 8.57 s, 157.4 MB | 86.43 G, 28.83 G, 8.53 s, 157.0 MB |
| `_proof_1_1` | 1,991.5 G, 643.1 G, 189.5 s, 160.7 MB | 1,992.2 G, 645.4 G, 193.2 s, 157.2 MB |
| s8 | 10.238 G, 3.653 G, 1.09 s, 99.0 MB | 10.242 G, 3.596 G, 1.08 s, 97.8 MB |
| all.tasks | 68.80 G, 24.43 G, 7.34 s, 135.6 MB | 68.83 G, 24.29 G, 7.27 s, 135.3 MB |
| `N;P;D` with a back-reference | 0.389 G, 0.109 G, 1.5 MB | 0.391 G, 0.108 G, 1.5 MB |
| mark loop 3.2 MB | 0.946 G, 12.8 MB | 0.946 G, 12.8 MB |
| hold h1m20k | 12.794 G, 2.674 G, 3.6 MB | 12.800 G, 2.659 G, 3.6 MB |

All md5s as n30's (s8 `58105507`, all.tasks `4c9efbcf`).  The rows of
`local-data/br.sh` (back-references without an anchor): +0.2 to +0.4 %
instructions on five (one byte twice 557.6 → 559.9 M, byte, gap,
byte 792.6 → 796.0 M), cycles the same; three bytes far −12.8 %
(32,951 → 28,730 M).

### A fuzzer killed from outside

A GNU sed in an endless loop was found 39 minutes after its fuzzer
was gone: `seq.py` runs each sed as a session of its own and kills it
at its timeout, but a fuzzer that is itself killed (by `guard`, or with
its gate) cannot, and the session is out of reach of a kill of the
gate's group.  The runs of `seq.py`, `slowref.py` and `stress.py` now
end themselves: a watcher in the run's shell kills the run's group when
the fuzzer is gone, and `ulimit -t` caps the CPU time (3 × the timeout
+ 10 s; 30 minutes in `stress.py`).  The A/B above was measured after.

### Open after this round

- Back-references after a long middle that ends in bytes, not at the
  end of the buffer: `s/\(.[^;]*\)\([a-z ]*\)[^}]*[^}]*}[^\n]*\n*[^ab]\1}/[\1]/g`
  after `G;G;x` (seed 9201, case 644): 6 × GNU sed's time on 6 lines,
  20 × and 1.7 GB (GNU sed 8 MB) on 9: every (start, end) of the group
  is a key of the memory, and the middle is walked for each.  The
  middle does not read the group: where it can come to the
  back-reference is the same for every key.  A table of that, made once
  for all the ends of one start, is the general answer; `recurs` and
  `AGAIN_END` are its two cheap cases.
- The memory's room (section 15) lets such a search grow to gigabytes
  while it pays; GNU sed stays at megabytes.  A bound by the buffer is
  not measured.
- GNU sed 4.10 finds no match for `\(\)\(..*\)\(..*\)\2\3\2\1` on
  `b-b-b` (and for `\(a*\)\(..*\)\(..*\)\2\3\2\1`, `slowref` seed 9101,
  case 271), where sedes, as n30, finds one: an accident of gnulib with
  an empty group read after repeated back-references.  It wants a
  refusal stated by structure; not made in this round.

## 20. Tenth round 12-09 (night): what addresses cost, and a run that gives back

### Counted, not timed (`--features icnt`)

The profile by command (section 19) read a clock at every command and
said addresses were up to 28 % of the time.  A measuring build now reads
the instructions the thread has retired (`thread_selfcounts`, 1,632
instructions a read, the same every time) around the parts of one
command in 16 (by a hash of the count): the chain, the address, the
command, every regex call, and the parts of `Regex::exec`.  The cost of
a read is taken off each region for every read inside it; what a read
costs in the run beyond that (14 instructions) is measured by an empty
region per sampled command and taken off too.  Per engine it writes the
calls by path and the instructions (`SEDES_ICNT_ENG`, a tsv with the
text of the regex).  `SEDES_ICNT_DOUBLE` asks every one-regex address
twice: the second asking is what an address costs at the least (the
table of byte places is warm by then).

`_proof_1_3` on n35 (820.5 G; the measuring build retires 890 G, the
shares are of that):

| | G | % |
|---|---|---|
| addresses (`{` 217, `b` 43, `s` 12) | 272 | 30.5 |
| of it, inside the engine | 180 | 20.2 |
| the same, asked twice (`SEDES_ICNT_DOUBLE`): the second asking | 170 | 20.7 of 820 |
| `s` commands, whole | 491 | 55.2 |
| of it, the regex searches / the loop of `s///g` | 391 / 45 | 43.9 / 5.1 |
| chains (`runs`) | 23 | 2.6 |
| jumps, `t`, commands not selected, other commands | 51 | 5.7 |

`Nat.two_pow` alike: addresses 30.2 %, the second asking 20.8 G of
86.4 G.  So addresses are a fifth to a quarter of the kernel, ~500 M
calls of ~350 instructions; dispatch around them (`match_regex`, the
loop) is the rest of the 30 %.

### By shape of the regex

The engines of `_proof_1_3` by the shape of their regex (local-data/addr/shapes.py; the
path is the one `Regex::exec` takes at the call):

| shape | % | addresses % of it | regexes (called) | path | instr/call |
|---|---|---|---|---|---|
| general, literal start | 30.5 | 14 | 3006 (984) | literal start 95 % | 2,250 |
| byte after a walk (`~=[^;]*;[LS…]`, `^[^;]*[(2<F…];`) | 8.5 | 74 | 387 (227) | literal start 68 %, automaton 26 % | 757 |
| key look-up (a back-reference) | 7.3 | 2 | 124 (57) | backtracker | 6,933 |
| literal anywhere | 7.2 | 91 | 43,061 (4,609) | literal start | 237 |
| the record `{[vxT] [^}]*}` | 4.7 | 0 | 1 | sequence, `s///g` loop | 44,009 |
| literals and sets | 4.0 | 94 | 47 (39) | literal start, sequence | 455 |
| walks `[^;]*;` × k | 3.3 | 53 | 41 (31) | sequence | 814 |
| text then `.*` | 2.8 | 0 | 13 (8) | literal start, sequence | 5,536 |

Every shape but one already had its own executor.  The one that did
not: a byte decided after a walk, anchored, `^[^;]*[(2<FPZdnx];` (the
dispatcher of `:ns`), 84 regexes, 26 M calls, 1,411 instructions a
call, 4.1 % of `_proof_1_3`: the run `[^;]*` is followed by a set it
shares bytes with, so the sequence was not decided (section 18), and
the automaton read it.

The idea of the brief, remembering where the shared prefix of
consecutive addresses ends, was tried in its general form first:
the runs of a sequence asked the table of byte places (`Occ`) where
their byte stands, so a walk to the same `;` by the next address of a
tree is not read again.  It lost 0.7 % on `Nat.two_pow` (the walks are
short; the lookup is not cheaper than eight bytes at a time) and was
taken out.

### A run that gives back (`Op::Give`)

A run of a set S followed by k single bytes or sets each inside S, and
then a byte or set that shares nothing with S (or the end, `$`), has one
match from a place or none: the run stops at the first byte not in S,
which can only be the last element's place, and the k elements stand
right before it.  So the sequence is decided after all: the run is read
as before, then `Give(k)` steps back k bytes (no match if the run took
fewer), and the k elements are compared there.  At most `GIVE_MOST`
(8) bytes.  Groups between the elements are not taken.  Debug builds
compare every answer of a sequence with the automaton, as before;
`fuzz/seq.py` now makes such shapes (one regex in five).

The `:ns` dispatcher goes from 2,830 instructions a call to 310 on a
pattern space of 760 bytes; the same rule takes other regexes of the
kernel off the automaton, and `s` searches on a grown pattern space
with them (the grown path of `s` 90 G → 42 G in the measuring build).

### Measured

`local-data/ab.sh` n35 against n36, two rounds each, the least cycles
(load 3 to 4: another agent measured beside it, so cycles and wall are
±3 %):

| | n35 | n36 | |
|---|---|---|---|
| `_proof_1_3` | 820.5 G, 265.7 G cycles, 79.6 s, 160.5 MB | 792.0 G, 255.0 G, 76.7 s, 159.8 MB | −3.5 % instructions, −4.0 % cycles |
| `Nat.two_pow` | 86.43 G, 29.17 G, 8.73 s, 156.7 MB | 83.68 G, 27.97 G, 8.35 s, 156.3 MB | −3.2 %, −4.1 % |
| `_proof_1_1` | 1,992.6 G, 646.8 G, 189.1 s, 157.3 MB | 1,918.1 G, 620.3 G, 184.3 s, 161.7 MB | −3.7 %, −4.1 % |
| s8 | 10.234 G, 3.576 G, 1.07 s, 100.3 MB | 10.100 G, 3.508 G, 1.05 s, 97.2 MB | −1.3 % |
| all.tasks | 68.79 G, 23.97 G, 7.19 s, 136.0 MB | 67.77 G, 23.53 G, 7.05 s, 134.8 MB | −1.5 % |
| `N;P;D` with a back-reference | 0.389 G | 0.384 G | |
| mark loop 3.2 MB | 0.945 G, 12.8 MB | 0.946 G, 12.8 MB | |
| hold h1m20k | 12.801 G, 2.686 G cycles | 12.799 G, 2.697 G | |

All md5s as n35's (s8 `58105507`, all.tasks `4c9efbcf`).  `bench/run.sh`:
every row the same or fewer (`loop t` −2 %, `records: s///g, groups`
−2 %); `long fields: search` printed 0.38 → 0.39 G, measured again
370 M against 370 M.  `bench/long.sh` 11.38 → 11.39 G.

`GIVE_MOST` 2 / 8 / 32: `Nat.two_pow` 84.21 / 83.69 / 83.69 G, s8
10.137 / 10.099 / 10.098 G.  No cliff.

### What is left of addresses

After this round the engine inside addresses is ~197 G of the measuring
build's 890 G on `_proof_1_3`: sequences at a literal start 38 G,
anchored sequences 40 G, the search for the literal start 30 G, the
inner text 11 G, the automaton 15 G.  The calls are many and cheap:
244 M of them look for a literal (237 instructions a call, mostly the
first search for a byte in a pattern space that has just changed).
What a call costs before it reaches its executor (`match_regex`, the
choice in `Regex::exec`) is ~150 instructions on the plainest regex
(`/^/`): the next lever is the cost of a call, not a shape.

Gate (n36, seed 93601): `cargo test` release and debug; `local-data/gate4.sh`
(fuzz re 20k, grow 6k, look 4k, leave 6k, cmd 15k, run 8k, the debug
build re 4k + 3k, look 1k, leave 2.5k, leave on 40 lines 4k + 2.5k, seq
3k debug + 8k, twice 4k; `fuzz/stress.py` 150 × 3): DIFF 0 everywhere.

## 21. Eleventh round 12-10 (night): what a call costs before it reaches its executor

### The memory of n36 was not a loss

Section 20 had `_proof_1_1` at 157.3 MB on n35 and 161.7 MB on n36, one
run each.  Three runs each on a quieter machine (load 3 to 5, another
agent measuring; memory does not depend on load) give peak footprints
that fall in two groups about 4 MB apart, for both builds:

| | n35 | n36 |
|---|---|---|
| `_proof_1_3` | 160.7, 160.5, 160.8 MB | 159.7, 159.8, 160.1 MB |
| `Nat.two_pow` | 157.5, 158.4, 157.1 MB | 156.5, 156.2, 157.6 MB |
| `_proof_1_1` | 162.4, 162.4, 158.3 MB | 161.9, 158.5, 162.0 MB |

The +3 % was one run of each landing in a different group.  Nothing to
fix.  (local-data/logs/ram.n35n36.log)

### Where a call goes

A microbenchmark (local-data/call/m.sh): 100,000 lines of 60 bytes, a
script of 50 addresses `/re/bx`, each followed by `h` so that the
addresses are no chain (section 11's runs would pass them in one scan),
less the same script without the addresses.  A line-number address
costs 66 instructions (the interpreter's step and `match_address`); a
regex address on n36, above that:

| regex | n36 | n37 |
|---|---|---|
| `/^Q/` (anchored sequence, says no at its first byte) | 145 | 55 |
| `/^.Q/` | 167 | 77 |
| `/^[^;]*;Q/` | 190 | 100 |
| `/QZ/` (literal start, not there) | 80 | 27 |
| `/Q$/` (a sequence that is not anchored) | 170 | 138 |

An anchored literal that fails at its first byte cost more than a
search of the whole line for a literal.  The work was not in the
matching: a `/^Q/` went through five frames (`match_regex`,
`Regex::exec_seq`, `exec_seq_try`, `Seq::exec_anchored`, which held the
attempt with groups and the attempt without in one frame), each saving
and restoring its registers, and each asking again what the one before
it knew (is there an engine, is the regex the empty one, are groups
asked, which mode, is it anchored, is there a sequence).  On
`Nat.two_pow` (xctrace, instructions): `match_regex` 4.1 %, the
interpreter around it 6.6 %, `exec_seq_try` and `exec_anchored` 1.6 %,
the search for a literal start (`exec_pre`, `exec_found`,
`exec_seq_at`, three frames) 23 %.

(Tools: `local-data/xt/inst-sample.sh` takes `SYM=` for the binary to
read symbols from when what it launches is a wrapper (`td.sh`, the kernel
on stdin), and `pmi_lines.py` skips the symbols outside the binary with
`NOOUT=1`: their `atos -p` waits for a debugger permission this Mac does
not give, Developer Mode being off, and held the measure lock for 20
minutes.  lldb cannot step a run for the same reason.)

### What was stopped

- **An address asks its own engine.**  A command whose address is one
  regex of its own (`Hot::addr` 1, and 3 for the implied ones of
  section 16) is known from the start to need none of what
  `match_regex` does besides the search: no empty regex to resolve, no
  check of the groups an `s` asks of a regex an address compiled, no
  mode (yes or no), no start but 0.  `hot_of` gives those numbers only
  to a site with an engine (the empty regex goes the general way, as
  any other address), and `Exec::match_addr` calls
  `Regex::exec_addr` with nothing else around it.
- **The search of an address has no frames of its own.**  For an
  address, the search for the literal start and what follows a hit
  (`exec_pre`, `exec_found`, `exec_seq_at`), and an anchored sequence
  that is not waiting, are in the interpreter's loop.  The anchored
  sequence is entered at `Seq::exec_anchored_as::<0>`, one function a
  mode: the one that only says yes or no saves no more registers than
  its attempt needs.
- **`match_regex` resolves the rare cases out of line.**  The empty
  regex and the first `s` that asks groups of an address's regex
  (`resolve_site`, cold); the common call reads the site once.
- **The searches of `s` keep their frames.**  The same inlining in
  `Regex::exec` (what `s` and two-address ranges call) made every call
  of `s` save more registers than the frames it saved: `many commands`
  (ten `s/a/b/` a line) +0.8 %, `s///g class` +1.3 %.  So `exec` keeps
  the shape of n36 (`exec_pre_out`, `exec_found_out`, `exec_seq_out`:
  one frame each, as `exec_pre`, `exec_found` and `exec_seq` were), and
  only `exec_addr` inlines.

Nothing here is a constant.  The way there, on `Nat.two_pow` / s8
(instructions, G): n36 83.70 / 10.10; the anchored attempt by mode, the
frame of `exec_seq_try` gone and `match_addr` 82.46 / 9.91;
`resolve_site` 82.33 / 9.89; the literal-start search inlined in
`exec` for every caller 80.66 / 9.60, which `many commands` and `s///g
class` paid for; inlined for addresses only (n37) 79.58 / 9.48.  Two of
the builds in between ran `hold h1m20k` and the mark loop, the same
instructions, in 8 to 11 % more cycles, and the builds around them did
not: where the code lands, not what it does.  n37 is checked on both
(below).

Tried and dropped: an anchored sequence that says no by its first
element before the attempt is set up (`lead_fails`): `/^Q/` 143 → 94
instructions, but `/^.Q/` and `/^[^;]*;Q/` +10 to 17 and `Nat.two_pow`
+0.02 %; `match_addr` in a frame of its own: +1.2 % on `Nat.two_pow`.

### Measured

`local-data/ab.sh` n36 against n37, three rounds, the least cycles (load
3.5 to 4.6; the gate ran beside it):

| | n36 | n37 | |
|---|---|---|---|
| `_proof_1_3` | 792.0 G, 254.1 G cycles, 75.5 s, 159.8 MB | 757.5 G, 251.1 G, 75.2 s, 159.8 MB | −4.4 % instructions, −1.2 % cycles |
| `Nat.two_pow` | 83.70 G, 28.01 G, 8.41 s, 156.8 MB | 79.58 G, 27.44 G, 8.11 s, 156.7 MB | −4.9 %, −2.0 % |
| `_proof_1_1` | 1,918.0 G, 615.0 G, 181.3 s, 159.5 MB | 1,832.2 G, 612.2 G, 183.6 s, 162.5 MB | −4.5 %, −0.5 % (wall and memory: below) |
| s8 | 10.102 G, 3.481 G, 1.02 s, 97.0 MB | 9.480 G, 3.396 G, 1.00 s, 97.1 MB | −6.2 %, −2.4 % |
| all.tasks | 67.79 G, 23.34 G, 6.87 s, 137.8 MB | 63.23 G, 22.80 G, 6.70 s, 135.7 MB | −6.7 %, −2.3 % |
| `N;P;D` with a back-reference | 0.384 G, 0.106 G | 0.379 G, 0.105 G | |
| mark loop 3.2 MB | 0.947 G, 0.166 G, 12.8 MB | 0.946 G, 0.165 G, 12.8 MB | |
| hold h1m20k | 12.802 G, 2.672 G, 3.6 MB | 12.797 G, 2.679 G, 3.6 MB | |

Measured again, the binaries in turn under the lock (local-data/call/study3.txt,
load 2.9 to 4.1): the mark loop 15 times each, the least 0.163 against 0.163 G
cycles; hold 15 times, 2.674 against 2.674 G; all.tasks 6 times, 23.27 against
22.81 G cycles, 6.75 against 6.56 s, 135.4–137.2 against 135.3–137.6 MB.
`_proof_1_1` three times each at load 1.7 to 3.5 (local-data/call/p11.txt):
626.5 against 614.4 G cycles (−1.9 %), 184.2 against 181.4 s (−1.5 %);
its peak footprint has the two groups of the first part of this section,
158.4–162.1 against 161.9–163.9 MB, and four more runs each, the two
builds side by side (local-data/call/ram2.txt): 159.7, 163.1, 163.1,
164.2 against 162.6, 162.8, 162.9, 164.0 MB.  No loss of memory.

All md5s as n36's.  `bench/run.sh`: no row has more instructions or a longer wall (two decimals); with four (local-data/call/run4.sh, n36 in the place of GNU sed, three runs each, the least) `address regex, rare` −5.6 %, `delete the tail` −4.1 %, `address regex, .*` −3.2 %, `many commands` −1.9 %, `anchored s` −1.6 %, `s///g class` −1.6 %, the rest −1.4 % to +0.0 %, and `copy (p;d)` +0.9 % and `hold space join` +0.7 %, within what the same binary does from run to run (below).  `bench/long.sh` 11.39 → 10.91 G (−4.2 %), 0.77 → 0.75 s.

The instruction counts of `/usr/bin/time` move by ±1 % from run to run
on rows under 0.2 G (the kernel's share: page faults of a growing hold
space); `hold space join` measured ten times each is 191.2 against
192.4 M by the median, 191.6 against 191.4 M by the least.

### What is left of a call

An address on n37 costs 27 to 138 instructions above the interpreter's
step where it used to cost 80 to 190.  What is left is the work: the
literal start's search (`Occ`, memchr over a pattern space of ~800
bytes that has just changed: 87 M searches on `Nat.two_pow`, 35 M of
them reading bytes no search had read since the last change, 9.8 G bytes
read up to the places found) and the automaton (`Engine::exec`, 16 % of `Nat.two_pow`).  The
next lever is not the call but what the table of byte places forgets:
an `s` that rewrites the front of a long pattern space makes every
address read the rest again, though the places after the change only
moved.  A table that keeps the places before the change, and the places
after it shifted by the change in length, would read only the new
bytes.

Gate (n37, seed 94101): `cargo test` release and debug; `local-data/gate4.sh` (the same parts as section 20, seeds 94101 to 94123; `fuzz/stress.py` 150 × 3, cases 135, 130, 129): DIFF 0 everywhere.  An earlier gate of a build in between (seed 93801) had one DIFF in the grow fuzzer, "sedes: time or memory": the case runs in 0.13 s and 99 MB on that build, as on n36, and the fuzzer on the same seed again gave DIFF 0 (a stall of the machine at load 5).

## 22. Twelfth round 12-10: the rows that sat in noise, and what an edit leaves of the table of byte places

### User-space counts (`local-data/xt/el0.sh`)

`/usr/bin/time` counts the kernel too, and on the short rows of
`bench/run.sh` its share (reads, writes, page faults of a growing hold
space) moves by ±1 % from run to run.  xctrace's CPU Counters can count
at EL0 only: the PMI samples of the process (one every 20,000 user
instructions) times 20,000 give its user-space instructions to ±0.05 %
(`el0.sh`, `el0-rows.py`, `el0-scripts.py`; the input of `bench/run.sh`
is `local-data/bench-in/in`).  The owner judges by cycles, wall and
memory; these counts only say where to look.

| | n36 | n37 | n38 |
|---|---|---|---|
| `copy (p;d)`, EL0 instructions (5 runs, median) | 86.84 M | 86.62 M | |
| `copy (p;d)`, cycles (least of 31) | 37.90 M | 37.76 M | 37.51 M |
| `hold space join`, EL0 | 137.64 M | 138.62 M | 131.90 M |
| `hold space join`, cycles (least of 31) | 59.61 M | 59.57 M | 58.43 M |
| `-n '$p'`, EL0 | 67.50 M | 67.74 M | 61.18 M |
| `-n 'H;${x;p}'`, EL0 | 92.70 M | 93.68 M | |

`copy` lost nothing.  `hold space join` had +0.7 % user instructions in
n37 (+5 a line, all of it from the `$` address of the block: `$p` +1.4
a line, `H` alone −0.1), the bigger `run` of n37 paying around the call
to `match_an_address`, but not one cycle more (59.57 against 59.61 M).

### `$` and a line number alone

`match_address` (inlined in the loop) answered a single address by a
call to `match_an_address`, which matched the kind of address again and
asked `test_eof`.  Now a line number alone is compared there, and `$`
alone says no at once while the input buffer has bytes after the line
(the first thing `test_eof` asks); everything else goes as before.  Two
other forms were measured: new kinds in `Hot` (4: `$`, 5: a number),
which gave the same rows but +0.25 % instructions on `Nat.two_pow` (the
loop's `match` grew), and the fast `$` inside `match_an_address`, which
saved nothing (the call is the cost).  Putting the ranges out of line as
well (`match_range`) measured the same as n38 within noise.

### Measured

`local-data/ab.sh` n37 against n38, three rounds, the least cycles (load
4 to 7, the gate beside it):

| | n37 | n38 | |
|---|---|---|---|
| `_proof_1_3` | 757.5 G, 255.6 G cycles, 78.2 s, 160.1 MB | 756.0 G, 251.7 G, 76.1 s, 159.6 MB | −1.5 % cycles |
| `Nat.two_pow` | 79.59 G, 27.39 G, 8.23 s, 156.8 MB | 79.41 G, 27.49 G, 8.25 s, 156.1 MB | (below) |
| `_proof_1_1` | 1,832.1 G, 611.3 G, 182.5 s, 162.3 MB | 1,828.4 G, 605.6 G, 179.9 s, 161.9 MB | −0.9 % |
| s8 | 9.483 G, 3.444 G, 1.04 s, 97.8 MB | 9.458 G, 3.420 G, 1.02 s, 97.0 MB | −0.7 % |
| all.tasks | 63.22 G, 22.94 G, 6.91 s, 135.5 MB | 63.04 G, 22.84 G, 6.87 s, 135.0 MB | −0.4 % |
| `N;P;D` with a back-reference | 0.381 G, 0.106 G | 0.375 G, 0.106 G | |
| mark loop 3.2 MB | 0.946 G, 0.165 G, 12.8 MB | 0.946 G, 0.164 G, 12.8 MB | |
| hold h1m20k | 12.795 G, 2.684 G, 3.6 MB | 12.796 G, 2.681 G, 3.6 MB | |

`Nat.two_pow` again, 7 runs each in turn (`local-data/q7.sh`): 27.92
against 27.74 G cycles (−0.7 %), 8.42 against 8.36 s; s8 9 runs: 3.456
against 3.420 G (−1.0 %).  All md5s as n37's.  Every row of
`bench/run.sh` 11 times each in turn (`call/rowscyc.sh`, cycles), then
the rows within 1 % 21 to 41 times (`call/cyc4.sh`, with a copy of n37
as a control): no row is slower beyond what n37 does against itself;
`s///g class` was +0.9 % twice and +0.05 % the third time, while n37
alone moved between 238.3 and 239.9 M cycles.  `bench/long.sh` 10.91 →
10.92 G, 0.78 → 0.77 s.  Memory: the same everywhere.

### What an edit leaves of the table of byte places (dropped)

Section 21 ended on the idea: after an `s`, keep what `Occ` knew of the
bytes before the edit, move what it knew after it, and read only the new
bytes.  The ceiling first, with a table that knows every place and is
told every edit (a shadow in the `prof` build that diffs the buffer
against the one it last saw):

| | n37 reads (calls / bytes) | the ideal table (calls / bytes + new bytes) |
|---|---|---|
| `Nat.two_pow` | 87.2 M / 19.80 G | 60.1 M / 10.60 + 2.08 G |
| `_proof_1_3` | 802.8 M / 242.4 G | 559.2 M / 155.3 + 17.9 G |

memchr costs ~0.30 instructions a byte (and ~50 a call past 64 bytes;
a microbenchmark), so the bytes are 2.1 G of 79.6 G and 20.5 G of 757.5
G: 2.7 % at best, before the scans of new bytes are made calls and
before the table pays for keeping itself.  The build (`Occ::edit(a, m,
r)` at every `s` and `D`, eight edits remembered, a byte mended when it
is next asked: the places before the first edit kept, after the last
one moved, the new bytes read up to the first hit) passed the gate (seed
95101, DIFF 0) and lost: `Nat.two_pow` +0.2 % instructions, s8 +0.7 %;
keeping only the places before the edit +0.3 % / +0.7 %; eight edits
×1/4 and ×4 (2, 32): +0.1 / +0.6 % and +0.5 / +0.9 %.  The patch is
`local-data/patches/occ-incremental-t38.diff`.

What the table costs is not the bytes after an edit but the calls: 87 M
searches, half of the bytes (10 G of 19.8 G) read to the end of the
buffer for a byte that is not there.

Gate (n38, seed 95301): `cargo test` release and debug;
`local-data/gate4.sh` (all parts; `fuzz/stress.py` 150 × 3, cases 126,
128, 135): DIFF 0 everywhere.


## 23. Thirteenth round 12-10 (evening): what a call of memchr costs in cycles, and one branch for the first 64 bytes

### Anatomy (`Nat.two_pow`, n38)

Counted in a `prof` build (counters in `Occ::next0` by what was known
and by caller; the patch `local-data/patches/occ-absent-bits-o39.diff`
keeps them), sampled with xctrace (`local-data/xt/inst-sample.sh`,
`EVENT=CORE_ACTIVE_CYCLE` and `BRANCH_MISPRED_NONSPEC`; `FIXED_CYCLES`
is refused by xctrace as "event unavailable"), and a microbenchmark of
memchr 2.8.4 alone (`local-data/mcb`: instructions and cycles a call by
length, from `/usr/bin/time -l`):

| | `Nat.two_pow` | `_proof_1_3` |
|---|---|---|
| `Occ::next` calls | 173.6 M | 1,521 M |
| answered from the list / known absent | 59.8 M / 28.0 M | 493.5 M / 236.4 M |
| memchr calls | 85.8 M | 791.2 M |
| hits, bytes read to them | 73.4 M, 9.87 G | 686.2 M, 148.3 G |
| misses (to the end of the buffer), bytes | 12.4 M, 8.75 G | 105.0 M, 82.9 G |
| calls past a full list (5 places), bytes | 40.6 M (47 %), 1.18 G | 451.6 M (57 %), 13.4 G |
| calls after a known place that read to the end | 6.9 M, 5.40 G | 59.2 M, 52.0 G |
| hits within 16 / 64 / 256 bytes / further | 23.9 / 39.8 / 7.7 / 1.9 M | 249 / 340 / 81 / 16 M |

The literal-start search of addresses (`Regex::starts`) makes 64.4 M of
the 85.8 M calls on `Nat.two_pow`, and 40.1 M of the calls past a full
list.

memchr alone, in a loop that the predictor learns: ~6 cycles a call and
0.044 cycles a byte (35 cycles for 800 bytes; 4 cycles for a hit in the
first 16 bytes).  In the run the predictor cannot learn where the byte
stands: 28.5 % of all mispredicted branches of `Nat.two_pow` are in
memchr's `One::find_raw` (its first 16 bytes, the loop, which of four
registers), ~87 M, about one a call.  So, in cycles (27.7 G):

| | cycles | % |
|---|---|---|
| (a) the fixed cost of a call, 85.8 M × ~6 | ~0.5 G | ~1.9 |
| (b) the mispredicted exit, ~87 M × ~13 | ~1.1 G | ~4.1 |
| (c) bytes read to the end of the buffer (misses), 8.75 G × 0.044 | ~0.39 G | ~1.4 |
| (d) bytes read to a hit, 9.87 G × 0.044 | ~0.43 G | ~1.6 |

which agrees with the samples (memchr's code, inlined into `Occ::next0`
and the others, ~8 % of the cycles against ~8.5 % of the
instructions).  The bytes to the end of the buffer, the half of the
bytes that section 22 pointed at, are 1.4 % of the cycles: cheap,
because memchr reads 64 bytes in a few cycles.  The branch is the cost.

### What was measured and dropped

Ceilings first (counters), then builds, `Nat.two_pow` and s8, cycles
least of 3 to 5 runs (local-data/logs/q9.log, q10.log):

- **Bytes known absent across edits** (`absent`: learnt when a search
  read the whole buffer and found none; kept over `D`, cuts, `z` and an
  `s` whose replacement text has no such byte): answers 1.39 M misses
  and 1.19 G bytes on `Nat.two_pow` (11.6 M, 11.2 G on `_proof_1_3`),
  ~0.05 G cycles, 0.2 % at most.  Built: +1.0 to +1.8 % instructions,
  cycles ±0.5 % (noise).  Dropped.
- **Longer lists** (`OCC_N` 1 / 2 / 3 / 5 / 10 / 20): 10 and 20 lose
  (+1.3 %, +3.2 % cycles), 1 to 5 the same within noise.  A place
  looked up in a longer list costs what memchr costs for it.
- **Every place of a hot byte as bits** (built when the calls past the
  list have cost as much as reading the rest of the buffer, with a call
  counted as 16 / 64 / 256 bytes): +5 % instructions, +2.5 to +3 %
  cycles.  The calls past a full list are 40.6 M of ~8 cycles: 1.2 %
  at most, less than building the bits costs.  Dropped.
- Neither a choice of a rarer byte of the literal nor memchr2/3 joined:
  the literal start tries 1.44 candidates a search (109.6 M for 76.0 M
  searches); the cost is the call, not the candidates.

### One branch for the first 64 bytes (`regex/find.rs`)

`find::at::<K>` (the whole buffer and a start) and `find::first::<K>` (a
slice), K = 1, 2 or 3 bytes: the 64 bytes at the start are compared in
four NEON registers, the equal bytes masked with their bit (1, 2, …,
128) and added pairwise three times into one u64 with a bit a byte.  One
branch, is the byte there; past the 64 bytes, memchr.  When fewer than
64 bytes are left and the buffer has 64, its last 64 are read and the
mask shifted; a buffer under 64 bytes goes to memchr.  On other
architectures it is memchr.  Debug builds compare every answer with
memchr (and the unit test `find::tests::as_memchr` every length below
300 and every start).

Used by `Occ::next0`, the runs of a sequence (`RunNot2`, `RunNot3`),
the automaton's skips (`Skip::find`) and its leaves (`LV_ONE`…`LV_THREE`
in both places).  Not by `find_byte` (below).

The window, ×1/4 to ×4 (`Nat.two_pow` / s8, cycles G, local-data/logs/q10win.log,
q10win2.log): n38 27.72 / 3.435; 16 bytes 28.41 / 3.482 (one register:
the branch is taken as often as not); 32 bytes 26.75 / 3.334; 64 bytes
25.63 / 3.282; 128 bytes 25.50 / 3.249, and again 64 / 128 / 256:
25.37 / 25.28 / 25.31 and 3.193 / 3.198 / 3.206.  Flat from 64 up; 64,
the fewest instructions.  By site (q10w3.log): `Occ` alone −3.3 % (w2),
with the sequences' and automaton's sets −5.5 %, with `find_byte`
−7.6 % on `Nat.two_pow`.

### The mark loop runs at one of two speeds

The mark loop (`-z`, one pattern space of 3.2 MB) takes 0.165 or 0.205 G
cycles a run, the same instructions; which one is decided per process
(the same binary and arguments give both) and how often by where the
code lands.  Runs of 20 with `ab.sh`'s arguments, slow ones: n38 6, 3, 9
(and 7 of 15 with a longer path); n39 with `find_byte` on `find::at`
17 of 20, 8 of 15; the same source with one dead test less 1 of 68 over
seven argument lengths; n39 as committed (`find_byte` back on memchr
after its two words) 8 of 20 and 17 of 40 (local-data/logs/q17.log to
q19.log and the runs in this section's log).  So it is no loss of this
round: n38 has it as often, and the least of three runs (`ab.sh`) only
says whether one of them was fast.  What it is is not known (the same
instructions, +40 M cycles, a short run that xctrace samples too
thinly); a longer input of the same shape would let it be sampled.

`find_byte` stays on memchr after its two words: `find::at` there was
−2 % cycles more on `Nat.two_pow` and s8, and made the slow speed of the
mark loop the usual one in the builds measured.

### Measured

The table is of the build with `find_byte` on `find::at` (`local-data/bin/sedes-w5`;
n39 as committed gives that up, above); n39 as committed against n38 on
`Nat.two_pow` and s8, 5 rounds (q10w3.log, the same source but for a
dead test): 26.19 against 27.72 G cycles (−5.5 %), 3.297 against 3.441
(−4.2 %); its whole table was queued behind another agent's runs
(local-data/q21.sh, logs/ab.n39g.txt).

`local-data/ab.sh` n38 against the build above, three rounds, the least cycles (load
4 to 7, another agent measuring beside it; a first run of this table was
thrown away: a 4-thread Gruszka probe ran beside it without the lock, at
3.0 GHz instead of 3.3; local-data/logs/ab.n39f.txt):

| | n38 | w5 | |
|---|---|---|---|
| `_proof_1_3` | 756.0 G, 252.2 G cycles, 76.0 s, 158.8 MB | 738.0 G, 232.1 G, 70.3 s, 159.8 MB | −8.0 % cycles, −7.5 % wall |
| `Nat.two_pow` | 79.39 G, 27.48 G, 8.13 s, 156.3 MB | 78.37 G, 25.37 G, 7.53 s, 156.4 MB | −7.7 %, −7.4 % |
| `_proof_1_1` | 1,828.4 G, 611.5 G, 182.4 s, 160.8 MB | 1,790.8 G, 563.6 G, 168.3 s, 161.3 MB | −7.8 %, −7.7 % |
| s8 | 9.469 G, 3.415 G, 1.01 s, 97.0 MB | 9.517 G, 3.252 G, 0.96 s, 97.3 MB | −4.8 %, −5 % |
| all.tasks | 63.06 G, 22.81 G, 6.76 s, 135.6 MB | 63.33 G, 21.51 G, 6.37 s, 136.8 MB | −5.7 %, −5.8 % |
| `N;P;D` with a back-reference | 0.376 G, 0.106 G | 0.379 G, 0.106 G | |
| mark loop 3.2 MB | 0.946 G, 0.167 G, 12.8 MB | 0.950 G, 0.203 G, 12.8 MB | (the two speeds, above) |
| hold h1m20k | 12.795 G, 2.675 G, 3.6 MB | 12.796 G, 2.717 G, 3.6 MB | (below) |

All md5s as n38's.  The build before this one (`find_byte` without its
words) ran the same table at load 5.7: `_proof_1_3` −7.3 % cycles,
`Nat.two_pow` −6.9 %, `_proof_1_1` −6.3 %, s8 −5.8 %, all.tasks −6.0 %
(local-data/logs/ab.n39.txt).  Memory: `Nat.two_pow` 7 runs each
(q13.log), 155.7–159.0 against 156.0–158.9 MB: the two groups of
section 21, no loss.

Every row of `bench/run.sh`, 11 rounds (q13.log), then the rows that
were not better 31 rounds with a copy of n38 as a control (q14.log,
cycles M, n38 / n39 / the copy): mark loop 166 / 167 / 164, hold join 59
/ 59 / 59, `N;P;D` 97 / 97 / 97, alternation 197 / 198 / 196, unanchored
span 196 / 195 / 196, `s///g class` 243 / 241 / 243, hold h1m20k (21
rounds, q13.log) 2,666 / 2,667.  Better: many commands −11 %, long
fields search −14 %, literal s −9 %, address regex rare −9 %, records
groups −2 %.  `bench/run.sh` against GNU sed: every output the same.
`bench/long.sh` three times against n38: 11.00 against 10.93 G
instructions, wall 0.85 / 0.88 / 0.78 against 0.84 / 0.80 / 0.77 s.

The rows of `bench/run.sh` and the 31-round checks above are of w5 as
well.  Gate: `cargo test` release and debug (with `find::tests::as_memchr`);
`local-data/gate4.sh` on w5 (seed 95601): DIFF 0 in every part but
`grow` 2, both "sedes: time or memory" at load 9 to 11 (a 4-thread
Gruszka probe beside it): the two cases (local-data/case/g9560, g9561)
run in 0.01 and 0.08 s alone, with the output of n38 and of GNU sed;
`fuzz/stress.py` 150 × 3 (cases 125, 134, 134) DIFF 0.  n39 as
committed (`local-data/gate5.sh`, seed 95801: seq 3k debug and 8k, re
10k, grow 3k, stress 150): DIFF 0.  An earlier gate of a build in
between had one grow case "time or memory" as well: 741 MB peak for
n29 to n39 alike, over the fuzzer's 512 MB (local-data/case/g95502).

## 24. Fourteenth round 12-12: a back-reference behind two loops, searched by its text

Sedno's "same text, same name" check (the dedup variant of the
reachability slice) looks a value up in a hold of 100–300 kB:
`s/^...\n.*{v \(-[0-9]*\)|\2}.*$/.../`, 40.8 % of a 30 s profile, 182 µs a
call.  Two costs, about half each (Mac, `sample`): the twin without
back-references, run over the whole buffer for an end that is the end
of the buffer anyway; and the ways out of `.*`, found by `{v -` (every
record) and each compared with `\2` over the long start the texts share.

### `leave_far`

The bytes behind the way out of a loop (`needle`, `{v -`) end at a loop
again (`[0-9]*`), and behind that one stand bytes known now (`far`:
`|`, the text of group 2, `}`).  A way out at `r` gets anywhere only
where `far` stands at `r + k` or later.  Where the second loop is over
one set, `far` stands right where its run ends: the places of `far`
are found by memmem from the last down (pieces of 16 kB, forward), the
run of the set before each is read back to its start `s` (memrchr where
the set lacks one to three bytes), and only the ways out whose `needle`
ends in `s..=f` are tried, from the highest down: the order of
`leave_loop`, without the places between windows, which lead nowhere.
Where the second loop is of another kind (or over every byte) the last
place of `far` bounds the ways out, and `leave_loop` goes on as before.
The longer of `needle` and `far` is looked for: `{D\2 \3|-[0-9]*}`
(Sedno's index form, `far` = `}`) was 4 to 5 times slower through
`far`.

### The twin's end

`run_bt_zero` counted the twin as of use when the search ended where
the twin said it would; an end at the end of the buffer is the one the
search alone assumes.  Now only an earlier end (or a no) counts, and the
twin of such a regex is let by as its other uselessness is.

### Measured (sedno-lx, `/usr/bin/time`)

- Repro (whm/sedes-ask, 200 real look-ups × 10): `look2.sed` 0.51 →
  0.04 s user (wall 0.60 → 0.12, of which I/O ~0.1), 2.7 / 2.8 MB; the
  index forms `vF.sed`, `v2.sed` the same (0.06–0.07 s).
- grid_shortest dedup kernel (frozen rch-dedup.kernelf, top0 lines in
  40 s, 2 runs): 270,875 / 271,591 → 417,470 / 426,838 (+55–57 %), user
  39 s both, peak 118.6 → 120.9 MB.
- `Nat.two_pow` slice (icw-base, 4 jobs): check 6.63 → 6.65 s wall,
  19.32 → 19.40 s user, 73.8 → 74.3 MB, 1528 ACCEPT both.

`fuzz/fuzz.py far`: records whose texts share long starts, records that
almost have the shape, second loops whose set holds bytes of what
follows, a group loop (the bound only), `I` (no `far`).
