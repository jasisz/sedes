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
#[cfg(feature = "icnt")]
mod icnt;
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
    if unsafe { exec::CMD_ON } {
        cmd_report(&sc, t1);
    }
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

/// profile, per command (`SEDES_CMDS` set; `SEDES_CMDS=N`: the N heaviest
/// commands, 40 if no number): where the time of the run went, by command
/// of the script, by kind of command and by label (the commands from a
/// `:label` to the next one, as a rule of a script is written), each split
/// into the chain of `runs` that starts at it, the address, and the
/// command; of the command, its regex searches, and the loop of `s///g`
/// (searches and replacements together); the rest of an `s` is building
/// the replacement and moving the buffer, of other commands what they do.
#[cfg(feature = "prof")]
fn cmd_report(sc: &script::Script, t0: std::time::Instant) {
    let p: &Vec<[u64; 8]> = unsafe { &*std::ptr::addr_of!(exec::CMD_PROF) };
    let outside = unsafe { *std::ptr::addr_of!(exec::CMD_OUTSIDE) };
    let top: usize = std::env::var("SEDES_CMDS").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
    // ticks to seconds: the run's wall time against its ticks
    let wall = t0.elapsed().as_secs_f64();
    let tick_s = {
        let a = regex::Regex::prof_ticks();
        let i = std::time::Instant::now();
        while i.elapsed().as_micros() < 2000 {}
        let b = regex::Regex::prof_ticks();
        i.elapsed().as_secs_f64() / (b - a).max(1) as f64
    };
    let (src, spans) = &sc.src;
    let text = |pc: usize| -> String {
        let (a, b) = spans[pc];
        let t = String::from_utf8_lossy(&src[a as usize..b as usize]).trim().trim_end_matches(';').trim_end().replace('\n', "\\n");
        if t.len() > 110 { format!("{}...", &t[..t.char_indices().nth(107).map_or(t.len(), |x| x.0)]) } else { t }
    };
    let line = |pc: usize| src[..spans[pc].0 as usize].iter().filter(|&&c| c == b'\n').count() + 1;
    let kind = |pc: usize| -> &'static str {
        use script::Kind::*;
        match &sc.cmds[pc].kind {
            Block(_) => "{", EndBlock => "}", Label => ":", B(_) => "b", T(_) => "t", TT(_) => "T", A(_) => "a", I(_) => "i", C(_) => "c",
            D => "d", DD => "D", Eq => "=", F => "F", G => "g", GG => "G", H => "h", HH => "H", L(_) => "l", N => "n", NN => "N",
            P => "p", PP => "P", Q(_) => "q", QQ(_) => "Q", R(..) => "r", S(_) => "s", W(_) => "w", WW(_) => "W", X => "x", Y(_) => "y", Z => "z",
        }
    };
    let tot = |q: &[u64; 8]| q[2] + q[3] + q[4];
    let all: u64 = p.iter().map(tot).sum::<u64>() + outside[0] + outside[1];
    let sec = |t: u64| t as f64 * tick_s;
    let pct = |t: u64| 100.0 * t as f64 / all.max(1) as f64;
    eprintln!("\nper command: {:.2} s in commands and around them ({:.2} s wall from the start of the run); reading lines {:.2} s, output at the end of a cycle {:.2} s", sec(all), wall, sec(outside[0]), sec(outside[1]));
    eprintln!("columns: share, seconds; times asked, times run; seconds in: chain of runs, address, command = regex searches (calls) + s///g loop + the rest (replacement, copies, the command itself)");
    let row = |name: String, q: &[u64; 8]| {
        let rest = q[4].saturating_sub(q[5]).saturating_sub(q[6]);
        eprintln!("{:6.2}% {:8.3} s  {:>11} {:>11}  chain {:7.3}  addr {:7.3}  cmd {:7.3} = search {:7.3} ({:>10}) + loop {:7.3} + rest {:7.3}  {}",
            pct(tot(q)), sec(tot(q)), q[0], q[1], sec(q[2]), sec(q[3]), sec(q[4]), sec(q[5]), q[7], sec(q[6]), sec(rest), name);
    };
    let mut ix: Vec<usize> = (0..sc.cmds.len()).filter(|&i| tot(&p[i]) > 0 || p[i][0] > 0).collect();
    ix.sort_by_key(|&i| std::cmp::Reverse(tot(&p[i])));
    eprintln!("-- the {} heaviest commands (line: text)", top);
    for &i in ix.iter().take(top) {
        row(format!("{}: {}", line(i), text(i)), &p[i]);
    }
    let add = |a: &mut [u64; 8], q: &[u64; 8]| a.iter_mut().zip(q.iter()).for_each(|(x, y)| *x += y);
    let mut by_kind: std::collections::BTreeMap<&str, [u64; 8]> = Default::default();
    for i in 0..sc.cmds.len() {
        add(by_kind.entry(kind(i)).or_default(), &p[i]);
    }
    let mut v: Vec<_> = by_kind.into_iter().collect();
    v.sort_by_key(|(_, q)| std::cmp::Reverse(tot(q)));
    eprintln!("-- by kind of command");
    for (k, q) in &v {
        row(format!("{}", k), q);
    }
    // by label: the commands from a label to the next
    let mut by_label: Vec<(usize, [u64; 8], usize)> = Vec::new();
    let mut cur = usize::MAX;
    for i in 0..sc.cmds.len() {
        if matches!(sc.cmds[i].kind, script::Kind::Label) || i == 0 {
            by_label.push((i, [0; 8], 0));
            cur = by_label.len() - 1;
        }
        if cur != usize::MAX {
            add(&mut by_label[cur].1, &p[i]);
            by_label[cur].2 += 1;
        }
    }
    by_label.sort_by_key(|(_, q, _)| std::cmp::Reverse(tot(q)));
    eprintln!("-- the {} heaviest labels (the commands from a label to the next; the first counts the times it was asked)", top);
    for (i, q, n) in by_label.iter().take(top) {
        let name = if matches!(sc.cmds[*i].kind, script::Kind::Label) { text(*i) } else { "(before the first label)".to_string() };
        let mut q = *q;
        q[0] = p[*i][0];
        q[1] = p[*i][1];
        row(format!("{}: {} ({} commands)", line(*i), name, n), &q);
    }
}
