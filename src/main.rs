//! sedes: a sed you can sit on.

/// profile: counts what is asked of the allocator, by the phase `PHASE` names
#[cfg(feature = "prof")]
pub mod count {
    use std::alloc::{GlobalAlloc, Layout, System};
    pub static mut PHASE: usize = 0;
    /// per phase: allocations, frees, reallocations, bytes asked for
    pub static mut N: [[u64; 4]; 10] = [[0; 4]; 10];
    pub struct Counting;
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            N[PHASE][0] += 1;
            N[PHASE][3] += l.size() as u64;
            System.alloc(l)
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            N[PHASE][1] += 1;
            System.dealloc(p, l)
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            N[PHASE][2] += 1;
            N[PHASE][3] += n.saturating_sub(l.size()) as u64;
            System.realloc(p, l, n)
        }
    }
    /// sets the phase, gives back the one before
    pub fn phase(p: usize) -> usize {
        unsafe { std::mem::replace(&mut *std::ptr::addr_of_mut!(PHASE), p) }
    }
}
#[cfg(all(feature = "prof", not(feature = "mi")))]
#[global_allocator]
static GLOBAL: count::Counting = count::Counting;

#[cfg(feature = "mi")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod exec;
mod regex;
mod runs;
mod script;

use script::ParseError;
use std::io::Read;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage(code: i32) -> ! {
    let t = "Usage: sedes [OPTION]... {script-only-if-no-other-script} [input-file]...\n\n\
  -n, --quiet, --silent          suppress automatic printing of pattern space\n\
  -e script, --expression=script add the script to the commands to be executed\n\
  -f script-file, --file=script-file\n\
                                 add the contents of script-file to the commands\n\
  -E, -r, --regexp-extended      use extended regular expressions in the script\n\
  -l N, --line-length=N          specify the desired line-wrap length for the `l' command\n\
  -s, --separate                 consider files as separate rather than as a single\n\
                                 continuous long stream\n\
  -u, --unbuffered               load minimal amounts of data from the input files and\n\
                                 flush the output buffers more often\n\
  -z, --null-data                separate lines by NUL characters\n\
      --help                     display this help and exit\n\
      --version                  output version information and exit\n\n\
sedes gives the output of the reference sed (4.10, C locale) or refuses the script.\n";
    if code == 0 {
        print!("{}", t);
    } else {
        eprint!("{}", t);
    }
    std::process::exit(code);
}

fn refused(what: &str) -> ! {
    eprintln!("sedes: refused: {}", what);
    std::process::exit(1);
}

const LONGS: &[(&str, char, bool)] = &[
    ("quiet", 'n', false),
    ("silent", 'n', false),
    ("expression", 'e', true),
    ("file", 'f', true),
    ("line-length", 'l', true),
    ("null-data", 'z', false),
    ("zero-terminated", 'z', false),
    ("regexp-extended", 'E', false),
    ("separate", 's', false),
    ("unbuffered", 'u', false),
    ("in-place", 'i', false),
    ("follow-symlinks", 'X', false),
    ("posix", 'X', false),
    ("debug", 'X', false),
    ("sandbox", 'X', false),
    ("binary", 'X', false),
    ("help", 'h', false),
    ("version", 'V', false),
];

fn real_main() -> i32 {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let args: Vec<Vec<u8>> = args
        .into_iter()
        .map(|a| {
            use std::os::unix::ffi::OsStringExt;
            a.into_vec()
        })
        .collect();
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut operands: Vec<Vec<u8>> = Vec::new();
    let mut quiet = false;
    let mut ere = false;
    let mut separate = false;
    let mut unbuffered = false;
    let mut null_data = false;
    let mut line_len: i64 = 70;
    if let Ok(c) = std::env::var("COLS") {
        if let Ok(t) = c.trim().parse::<i64>() {
            if t > 1 {
                line_len = t - 1;
            }
        }
    }
    let mut i = 0;
    let mut only_operands = false;
    let read_file = |name: &[u8]| -> Vec<u8> {
        use std::os::unix::ffi::OsStrExt;
        let mut b = Vec::new();
        let r = if name == b"-" {
            std::io::stdin().read_to_end(&mut b).map(|_| ())
        } else {
            std::fs::File::open(std::ffi::OsStr::from_bytes(name)).and_then(|mut f| f.read_to_end(&mut b)).map(|_| ())
        };
        if let Err(e) = r {
            eprintln!("sedes: couldn't open file {}: {}", String::from_utf8_lossy(name), e);
            std::process::exit(1);
        }
        b
    };
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if only_operands || a.len() < 2 || a[0] != b'-' {
            operands.push(a.clone());
            continue;
        }
        if a == b"--" {
            only_operands = true;
            continue;
        }
        let mut handle = |opt: char, val: Option<Vec<u8>>, i: &mut usize| {
            let mut need = |i: &mut usize| -> Vec<u8> {
                if let Some(v) = val.clone() {
                    return v;
                }
                if *i < args.len() {
                    *i += 1;
                    return args[*i - 1].clone();
                }
                usage(1)
            };
            match opt {
                'n' => quiet = true,
                'E' | 'r' => ere = true,
                's' => separate = true,
                'u' => unbuffered = true,
                'z' => null_data = true,
                'e' => chunks.push(need(i)),
                'f' => {
                    let n = need(i);
                    chunks.push(read_file(&n));
                }
                'l' => {
                    let v = need(i);
                    line_len = String::from_utf8_lossy(&v).trim().parse::<i64>().unwrap_or(0);
                }
                'i' => refused("in-place editing (-i)"),
                'h' => usage(0),
                'V' => {
                    println!("sedes {}\nA fast sed; not the reference implementation.", VERSION);
                    std::process::exit(0);
                }
                _ => refused("this option"),
            }
        };
        if a.starts_with(b"--") {
            let body = &a[2..];
            let (name, val) = match body.iter().position(|&c| c == b'=') {
                Some(p) => (&body[..p], Some(body[p + 1..].to_vec())),
                None => (body, None),
            };
            let name = String::from_utf8_lossy(name).to_string();
            let exact: Vec<_> = LONGS.iter().filter(|l| l.0 == name).collect();
            let cands: Vec<_> = if exact.is_empty() { LONGS.iter().filter(|l| l.0.starts_with(&name)).collect() } else { exact };
            if cands.is_empty() || (cands.len() > 1 && cands.iter().any(|c| c.1 != cands[0].1)) {
                usage(1);
            }
            let (_, opt, takes) = *cands[0];
            if !takes && val.is_some() && opt != 'i' {
                usage(1);
            }
            handle(opt, val, &mut i);
        } else {
            let mut k = 1;
            while k < a.len() {
                let c = a[k] as char;
                k += 1;
                match c {
                    'e' | 'f' | 'l' => {
                        let val = if k < a.len() { Some(a[k..].to_vec()) } else { None };
                        handle(c, val, &mut i);
                        break;
                    }
                    'i' => refused("in-place editing (-i)"),
                    'n' | 'E' | 'r' | 's' | 'u' | 'z' => handle(c, None, &mut i),
                    'b' => refused("the option -b"),
                    _ => usage(1),
                }
            }
        }
    }
    if chunks.is_empty() {
        if operands.is_empty() {
            usage(1);
        }
        chunks.push(operands.remove(0));
    }
    #[cfg(feature = "prof")]
    count::phase(1);
    #[cfg(feature = "prof")]
    let t0 = std::time::Instant::now();
    let mut p = script::Parser::new(script::Opts { ere, null_data });
    let res = p.parse_all(&chunks).and_then(|q| p.finish(q));
    let mut sc = match res {
        Ok(s) => s,
        Err(ParseError::Bad(m)) => {
            eprintln!("sedes: script error: {}", m);
            return 1;
        }
        Err(ParseError::Refused(m)) => refused(&m),
    };
    let files: Vec<String> = operands.into_iter().map(|o| String::from_utf8_lossy(&o).to_string()).collect();
    let cfg = exec::Config { quiet: quiet || sc.quiet, separate, unbuffered, delim: if null_data { 0 } else { b'\n' }, line_len };
    #[cfg(feature = "prof")]
    count::phase(2);
    #[cfg(feature = "prof")]
    let t1 = std::time::Instant::now();
    let mut ex = exec::Exec::new(&mut sc, cfg, files);
    #[cfg(feature = "prof")]
    count::phase(3);
    #[cfg(feature = "prof")]
    {
        let t = unsafe { *std::ptr::addr_of!(script::PROF_T) };
        eprintln!("start: parse {} us (regexes {} us, of that the regex parser {} us), set up {} us", (t1 - t0).as_micros(), t[0] / 1000, t[1] / 1000, t1.elapsed().as_micros());
    }
    let rc = ex.run();
    #[cfg(feature = "prof")]
    {
        count::phase(0);
        let n = unsafe { *std::ptr::addr_of!(count::N) };
        let cyc = unsafe { *std::ptr::addr_of!(exec::PROF_CYCLES) }.max(1);
        for (i, name) in ["other", "parse", "set up", "run: other", "run: automaton built", "run: regex call", "run: s result", "run: read, append, hold", "run: unions of a run", "-"].iter().enumerate() {
            eprintln!("alloc {:26} {:10} allocs {:10} frees {:9} reallocs {:12} bytes   per cycle {:.3}", name, n[i][0], n[i][1], n[i][2], n[i][3], (n[i][0] + n[i][2]) as f64 / cyc as f64);
        }
        eprintln!("cycles {}", cyc);
    }
    #[cfg(feature = "prof")]
    let runs_prof = ex.runs.prof;
    #[cfg(feature = "prof")]
    let runs = std::mem::replace(&mut ex.runs, runs::Runs::empty());
    std::mem::forget(ex);
    #[cfg(feature = "prof")]
    runs.report(&sc.engines);
    #[cfg(feature = "prof")]
    {
        eprintln!("runs: {} unions scanned, {} without a match, {} members passed", runs_prof[0], runs_prof[1], runs_prof[2]);
        unsafe {
            let r = *std::ptr::addr_of!(exec::PROF_RUNS);
            let b = [1usize, 2, 3, 5, 9, 17, 33, 63, 64];
            eprint!("failed calls by run of failures:");
            for w in b.windows(2) {
                eprint!("  {}..{}: {}", w[0], w[1] - 1, r[w[0]..w[1]].iter().sum::<u64>());
            }
            eprintln!("\nbytes offered to regexes: {}", *std::ptr::addr_of!(exec::PROF_LEN));
            eprintln!("pre: starts calls, candidates, memchr calls, of them extending knowledge, bytes to hits: {:?}", *std::ptr::addr_of!(regex::PROF_PRE));
            eprintln!("idle skips (none, 1, 2, 3 bytes, table): {:?}", *std::ptr::addr_of!(regex::PROF_SKIP));
            eprintln!("calls (-, -, miss, hit bool, hit span, hit caps): {:?}", *std::ptr::addr_of!(exec::PROF_KIND));
            eprintln!("backward scans (span, caps): calls, bytes stepped, bytes matched: {:?}; nodes walked {}", *std::ptr::addr_of!(regex::PROF_BACK), *std::ptr::addr_of!(regex::PROF_WALK));
            eprintln!("self-loop steps (bytes, runs): all, runs of 8+, 16+, 32+, 64+: {:?}", *std::ptr::addr_of!(regex::PROF_LOOP));
            let f = *std::ptr::addr_of!(regex::PROF_FWD);
            for (i, n) in ["miss unanchored", "hit unanchored", "miss anchored", "hit anchored"].iter().enumerate() {
                eprintln!("forward scans, {}: {} calls, {} bytes stepped, {} skipped", n, f[i].0, f[i].1, f[i].2);
            }
        }
        let mut v: Vec<_> = sc.engines.iter().filter(|e| e.prof.0 > 0).collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.prof.1));
        let total: u64 = v.iter().map(|e| e.prof.1).sum();
        let calls: u64 = v.iter().map(|e| e.prof.0).sum();
        eprintln!("regex time {} ticks, {} calls, {} regexes used", total, calls, v.len());
        let mut cat: std::collections::BTreeMap<String, (u64, u64, u64, u64)> = Default::default();
        for e in &v {
            let pat = &e.prof.3;
            let k = format!(
                "{}{}{}",
                if pat.starts_with(b"^") { "anch " } else if pat.starts_with(b"~") { "tilde " } else { "other " },
                if pat.windows(2).any(|w| w[0] == b'\\' && w[1].is_ascii_digit()) { "backref " } else if pat.windows(2).any(|w| w == b"\\(") { "groups " } else { "plain " },
                if e.prof.1 / e.prof.0 >= 50 { "slow" } else { "fast" }
            );
            let c = cat.entry(k).or_default();
            c.0 += e.prof.0;
            c.1 += e.prof.1;
            c.2 += e.prof.2;
            c.3 += 1;
        }
        for (k, c) in &cat {
            eprintln!("{:24} {:5.1}% time {:9} calls {:9} hits {:5} regexes {:5} t/call", k, 100.0 * c.1 as f64 / total as f64, c.0, c.2, c.3, c.1 / c.0);
        }
        {
            let mut t = [0u64; 8];
            for e in &v { for (a, b) in t.iter_mut().zip(e.wf()) { *a += b; } }
            eprintln!("caps hits {} walk ok {} waited {} start unknown {} ; ticks walk-ok {} back {}; giveups assert/both {:?}", t[0], t[1], t[4], t[5], t[6], t[7], unsafe { *std::ptr::addr_of!(regex::PROF_WF) });
            let mut m: Vec<_> = v.clone();
            m.sort_by_key(|e| { let w = e.wf(); std::cmp::Reverse(w[0] - w[1]) });
            for e in m.iter().take(45) {
                let w = e.wf();
                if w[0] == w[1] { break; }
                eprintln!("nowalk {:6} of {:6} caps (waited {:6} unknown {:6}) back ticks {:7} {}", w[0] - w[1], w[0], w[4], w[5], w[7], String::from_utf8_lossy(&e.prof.3[..e.prof.3.len().min(150)]).replace('\n', "\\n"));
            }
            m.sort_by_key(|e| std::cmp::Reverse(e.wf()[6]));
            for e in m.iter().take(25) {
                let w = e.wf();
                eprintln!("walk {:6} ticks {:7} {}", w[1], w[6], String::from_utf8_lossy(&e.prof.3[..e.prof.3.len().min(150)]).replace('\n', "\\n"));
            }
        }
        // the regexes that fail most often
        let mut m: Vec<_> = v.clone();
        m.sort_by_key(|e| std::cmp::Reverse(e.prof.0 - e.prof.2));
        for e in m.iter().take(40) {
            eprintln!("misses {:8} of {:8} calls {:6} t/call {:7} bytes/call  {}", e.prof.0 - e.prof.2, e.prof.0, e.prof.1 / e.prof.0, e.prof_bytes / e.prof.0, String::from_utf8_lossy(&e.prof.3[..e.prof.3.len().min(90)]));
        }
        for e in v.iter().take(40) {
            eprintln!("{:5.2}% {:9} calls {:8} hits {:6} t/call {:7} bytes/call  {}", 100.0 * e.prof.1 as f64 / total as f64, e.prof.0, e.prof.2, e.prof.1 / e.prof.0, e.prof_bytes / e.prof.0, String::from_utf8_lossy(&e.prof.3[..e.prof.3.len().min(110)]));
        }
    }
    // (the process ends here: nothing is freed piece by piece)
    std::mem::forget(sc);
    rc
}

extern "C" {
    fn signal(sig: i32, handler: usize) -> usize;
}

fn main() {
    unsafe {
        signal(13, 0); // SIGPIPE: default action, as any sed
    }
    #[cfg(feature = "prof")]
    unsafe {
        regex::PROF_REP = match std::env::var("SEDES_REP").as_deref() { Ok("back") => 1, Ok("walk") => 2, Ok("fwd") => 3, Ok("union") => 4, Ok("watch") => 5, Ok("noruns") => 6, _ => 0 };
    }
    let t = std::thread::Builder::new().stack_size(1 << 30).spawn(real_main).unwrap();
    let code = t.join().unwrap_or(4);
    std::process::exit(code);
}
