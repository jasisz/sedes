//! tests/cases.txt (written by tests/gen.py from GNU sed 4.10): for each case
//! sedes gives the same bytes and exit status, or refuses, or - where GNU
//! reports an error - fails too.  Nothing else is allowed.
use std::io::Write;
use std::process::{Command, Stdio};

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

#[test]
fn cases() {
    let text = include_str!("cases.txt");
    let (mut same, mut refused, mut errors) = (0, 0, 0);
    for case in text.split("\n\n") {
        let (mut args, mut inp, mut out, mut rc, mut name) = (Vec::new(), Vec::new(), Vec::new(), 0, "");
        for l in case.lines() {
            let (k, v) = l.split_at(2);
            match k {
                "A " => args.push(unhex(v)),
                "I " => inp = unhex(v),
                "O " => out = unhex(v),
                "R " => rc = v.parse().unwrap(),
                _ => name = v,
            }
        }
        if args.is_empty() {
            continue;
        }
        use std::os::unix::ffi::OsStrExt;
        let mut c = Command::new(env!("CARGO_BIN_EXE_sedes"))
            .args(args.iter().map(|a| std::ffi::OsStr::from_bytes(a)))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let mut stdin = c.stdin.take().unwrap();
        let _ = stdin.write_all(&inp);
        drop(stdin);
        let got = c.wait_with_output().unwrap();
        let code = got.status.code().unwrap_or(-1);
        if got.stderr.starts_with(b"sedes: refused") {
            assert!(code == 1 && got.stdout.is_empty(), "a refusal with output: {}", name);
            refused += 1;
        } else if (rc == 1 || rc == 4) && out.is_empty() && code == 1 {
            assert!(got.stdout.is_empty(), "an error with output: {}", name);
            errors += 1;
        } else {
            assert!(code == rc && got.stdout == out, "{}\n gnu: {} {:?}\n our: {} {:?}", name, rc,
                String::from_utf8_lossy(&out), code, String::from_utf8_lossy(&got.stdout));
            same += 1;
        }
    }
    eprintln!("same {}, refused {}, errors {}", same, refused, errors);
    assert!(same > 100);
}
