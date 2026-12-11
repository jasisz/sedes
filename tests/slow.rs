//! tests/slow/: back-references whose search once blew up (fuzzers'
//! cases, DESIGN.md section 19).  For each NAME.sed on NAME.in: the output
//! GNU sed 4.10 gives (its length and FNV-1a, tests/slow/expect.txt, written
//! by expect.py), and within a bound of twice GNU's seconds and half a
//! second (twenty times in a debug build, whose self-checks are slow).
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn slow() {
    let d = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/slow");
    let expect = std::fs::read_to_string(format!("{}/expect.txt", d)).unwrap();
    let k = if cfg!(debug_assertions) { 20.0 } else { 2.0 };
    for l in expect.lines() {
        let f: Vec<&str> = l.split(' ').collect();
        let (name, len, fnv, rc, secs) = (f[0], f[1].parse::<usize>().unwrap(), u64::from_str_radix(f[2], 16).unwrap(), f[3].parse::<i32>().unwrap(), f[4].parse::<f64>().unwrap());
        let bound = Duration::from_secs_f64(secs * k + 0.5);
        let t = Instant::now();
        let mut c = Command::new(env!("CARGO_BIN_EXE_sedes"))
            .env("LC_ALL", "C")
            .arg("-f").arg(format!("{}/{}.sed", d, name)).arg(format!("{}/{}.in", d, name))
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // the output is read on a thread, so that a child that writes much does not wait for us
        let mut so = c.stdout.take().unwrap();
        let rd = std::thread::spawn(move || {
            let mut v = Vec::new();
            std::io::Read::read_to_end(&mut so, &mut v).unwrap();
            v
        });
        let code = loop {
            if let Some(s) = c.try_wait().unwrap() {
                break s.code().unwrap_or(-1);
            }
            if t.elapsed() > bound {
                let _ = c.kill();
                let _ = c.wait();
                panic!("{}: over {:?} (GNU sed {} s)", name, bound, secs);
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let out = rd.join().unwrap();
        let mut h: u64 = 0xcbf29ce484222325;
        for &b in &out {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
        assert!(code == rc && out.len() == len && h == fnv, "{}: output {} bytes {:016x} status {}, GNU {} {:016x} {}", name, out.len(), h, code, len, fnv, rc);
        eprintln!("{}: {:?} (GNU sed {} s)", name, t.elapsed(), secs);
    }
}
