# Changes

Numbers are on an Apple M2 under `LC_ALL=C`; "Sedno declarations" are the heaviest declarations of Lean's `Init.Prelude` checked by [Sedno](https://github.com/jasisz/sedno) on sedes (`_proof_1_1`, `_proof_1_3`, `Nat.two_pow`). Every step is described and measured in [DESIGN.md](DESIGN.md), sections 17 to 23.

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
