# Changes

Numbers are on an Apple M2 under `LC_ALL=C`; "Sedno declarations" are the heaviest declarations of Lean's `Init.Prelude` checked by [Sedno](https://github.com/jasisz/sedno) on sedes (`_proof_1_1`, `_proof_1_3`, `Nat.two_pow`). Every step is described and measured in [DESIGN.md](DESIGN.md), sections 17 to 24. Numbers marked "Linux" are from a Debian container on the same M2.

## 0.5.0

Output is unchanged: byte for byte GNU sed 4.10 under `LC_ALL=C`, or a refusal. The same 243 cases in `cargo test` and `tests/slow/`; a new fuzz mode, `fuzz/fuzz.py far`.

- **A regex that is plain text is answered by its text, without automata.** `^text` (without `M`) is compared at the start of the buffer; text of two bytes or more anywhere is looked for by its first bytes and compared where they stand. No groups, no `I`, no back-references; a grown buffer hands the regex to its automata as before. Such regexes no longer keep an automaton (about 2.7 KB each) for the life of the process: 100,000 literal addresses tested once 333 MB → 60 MB; the 230 Sedno cycles 103 MB → 87 MB and the 1,838 cycles 141 MB → 121 MB, at the same time; Sedno's workers on all of `Init` 2.8 GB → 1.8 GB (Linux).
- **A back-reference behind two loops is searched by its text** (section 24). In `\n.*{v \(-[0-9]*\)|\2}` the bytes after the way out of `.*` end at a second loop, and after that loop stand bytes known once group 2 has matched: those are looked for from the end, and only the ways out whose bytes end where the second loop's run begins are tried. A look-up of 200 real keys ×10 in a hold of 100–300 kB: 0.51 s → 0.04 s user (Linux).
- **A pattern space that has only grown since it last changed (`G`, `N`) asks its sequence too**, once a growth, before the automaton: a name look-up `\005\(.*\)\n\(.*\)$` after `G` on a 19 kB buffer about 9 µs → 0.3 µs a call. The loop of `s///g` looks for a start of two bytes by both bytes, 64 at a time; the places of a literal start elsewhere are found by memchr, as before (the two-byte search cost the Sedno declarations 2 to 4 %).
- On the benchmarks of 0.4.0 the instructions and cycles are within 1 % (`bench/long.sh` −2.4 %): these rounds were about memory and about look-ups in long buffers.

## 0.4.0

Output is unchanged: byte for byte GNU sed 4.10 under `LC_ALL=C`, or a refusal. 243 cases in `cargo test` (179 in 0.3.0), and `tests/slow/`: four back-reference scripts that once blew up, checked against GNU's output with a time bound.

- **Back-references that are not anchored** (section 17). A group of fixed length with its back-reference at a fixed distance is found where the bytes stand twice, eight places at a time; other groups get their starts from one backward pass over the buffer. `bench/run.sh` back-reference row 5,474 M → 558 M instructions (GNU sed 14,165 M); "a word twice" 8,787 M → 6,719 M.
- **A regex that is one sequence is matched without the automaton** (section 18), and `s///g` goes through its matches in one loop. `_proof_1_3` 1,052.8 G → 820.3 G instructions (100.6 s → 78.0 s); `_proof_1_1` 2,515.5 G → 1,991.7 G (242.9 s → 190.1 s); 230 Sedno cycles 11.45 G → 10.23 G.
- **Back-references that blew up are bounded by structure** (section 19). The four cases in `tests/slow/` took from 3.6 s to more than five minutes; now each is under GNU sed (`seq42` 487 G → 57 M instructions). With `--features prof`, `SEDES_CMDS` prints a profile by command.
- **A run that gives back bytes to the sets after it is a decided sequence** (section 20): Sedno declarations −3.2 to −3.7 % instructions.
- **An address asks its own engine** (section 21): Sedno declarations −4.4 to −4.9 % instructions, −0.5 to −2.0 % cycles; `bench/long.sh` −4.2 %.
- **`$` and a line number alone are answered where the address is read** (section 22): Sedno declarations −0.7 to −1.5 % cycles; `-n '$p'` −10 % instructions.
- **The first 64 bytes of a search are compared at once, with one branch** (section 23): `_proof_1_1` 177.5 s → 169.9 s (cycles 602 G → 576 G, −4.3 %), `_proof_1_3` 74.8 s → 69.0 s (−7.9 %), `Nat.two_pow` 7.94 s → 7.74 s; memory within 1 MB.
- `--features icnt`: a measuring build that counts instructions by part of a command. The default build is unchanged and still has one dependency (`memchr`).

## 0.3.0

The crate is published as `sedes-sed`; the binary is `sedes`.
