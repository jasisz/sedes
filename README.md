<p align="center"><img src="assets/logo.svg" alt="sedes" width="420"></p>

**sedes** is a fast sed in Rust. Its output is byte for byte that of GNU sed 4.10 under `LC_ALL=C`, or it refuses the script before reading any input. It is a palindrome, and Polish for toilet: a sed you can sit on.

It exists because of [Sedno](https://github.com/jasisz/sedno), a Lean 4 kernel written in sed, which spends its life in GNU sed's regex engine. sedes knows nothing about Sedno: every optimisation is stated in terms of sed and regular expressions and shows on the generic benchmarks in `bench/`.

## Numbers

Against GNU sed 4.10 on an Apple M2 (instructions unless said otherwise; sedes as of the state table in DESIGN.md, before the last four rounds of 0.4.0, which took more off: see CHANGELOG.md):

| workload | GNU sed | sedes |
|---|---|---|
| 230 cycles of Sedno, 12 M regex calls | 120.7 G, 13.4 s, 580 MB | 10.2 G, 1.0 s, 98 MB |
| 1,838 cycles of Sedno, 89 M regex calls | 923 G, 99.5 s, 884 MB | 68.8 G, 6.9 s, 138 MB |
| `bench/run.sh`, 25 general scripts | | 2.8× to 548× fewer, median 6.8× |
| `bench/long.sh`, 600 guarded rules | 275.7 G, 32 s | 11.6 G, 0.9 s |
| a look-up in a megabyte of hold space | 177 ms | 55 µs |

End to end, Sedno checking Lean's `Init.Prelude` on 4 processes takes about 31–36 s on GNU sed and about 9–12 s on sedes: the rest of that pipeline is not sed.

## The contract

For every invocation sedes accepts, stdout, the files written by `w` and the exit status are those of GNU sed 4.10 with `LC_ALL=C`. What it cannot do exactly, it refuses: exit status 1, `sedes: refused: <what>` on stderr, nothing on stdout. Error message texts are not part of the contract.

Refused today, among others: `-i`, `R`, the escapes `\d \o \x \c`, case conversion in replacements (`\L \U \l \u \E`), and back-references in a few regex shapes where matching GNU's registers exactly would need GNU's own algorithm. Locales other than C are not supported.

The contract is checked by differential fuzzing against GNU sed (about a million cases in the logs of the last round, scripts in `fuzz/`), by 243 cases in `cargo test` with GNU's answers written down, by back-reference scripts that once blew up, run with a time bound (`tests/slow/`), and by GNU sed's own test suite (`gnu-suite/`).

Along the way the fuzzer found bugs in GNU sed, in the regex engine gnulib shares with glibc, and in macOS's regex: see [sed-bugs](https://github.com/jasisz/sed-bugs).

## Build

```sh
cargo install sedes-sed        # the binary is called sedes
# or, from a clone:
cargo build --release
./target/release/sedes -n 's/a\(b*\)c/\1/p' file
```

One dependency (`memchr`). `--features mi` uses mimalloc; `bench/pgo.sh` builds with profile-guided optimisation.

## Inside

A lazy DFA for the question "does it match, and where does it end", a backtracker with a memo for the registers GNU would give, literal prefilters, and incremental resumption after `N` and `G`. The whole story, with every measurement and every idea that did not work, is in [DESIGN.md](DESIGN.md); what changed between versions, in [CHANGELOG.md](CHANGELOG.md).

## License

MIT
