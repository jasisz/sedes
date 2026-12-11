//! A measuring build (`--features icnt`, `SEDES_ICNT=period`): the
//! instructions retired by the thread, read from its counters
//! (`thread_selfcounts`), around the parts of a command, for one command in
//! `period` (16 by default, chosen by a hash of the count).  A read costs a
//! fixed number of instructions (calibrated at the start); every region
//! takes off that cost for each read made inside it, nested ones included.
//! Calls and the bytes offered are counted for every command.  Printed to
//! stderr at the end of the run.

extern "C" {
    fn syscall(n: i32, ...) -> i32;
}

pub const CHAIN: usize = 0;
/// addresses by the command they guard (the op of `Hot`, and `{` apart from `b`)
pub const A_BLOCK: usize = 1;
pub const A_B: usize = 2;
pub const A_S: usize = 3;
pub const A_T: usize = 4;
pub const A_OTHER: usize = 5;
/// the engine inside a regex call made for an address / for an `s` search
pub const E_ADDR: usize = 6;
pub const E_S: usize = 7;
/// `do_subst` whole; its `match_regex` calls; its fused loop
pub const S_ALL: usize = 8;
pub const S_SEARCH: usize = 9;
pub const S_FUSED: usize = 10;
/// from the end of the address to the next command, by op: jump, `s`, `t`, other
pub const B_JUMP: usize = 11;
pub const B_S: usize = 12;
pub const B_T: usize = 13;
pub const B_OTHER: usize = 14;
/// a command whole (top of the loop to the next top or the end of the cycle)
pub const CMD: usize = 15;
/// from the end of an address that did not select to the next command
pub const B_NOSEL: usize = 16;
/// two readings one after the other, in the run: what a read costs there beyond `OVH`
pub const CAL: usize = 17;
pub const N: usize = 18;
const NAMES: [&str; N] = [
    "chain (runs.enter)",
    "addr of `{`",
    "addr of `b`",
    "addr of `s`",
    "addr of `t`",
    "addr of other",
    "  engine in addr calls",
    "  engine in s searches",
    "do_subst whole",
    "  s: match_regex calls",
    "  s: fused s///g loop",
    "after addr: jump",
    "after addr: s (incl do_subst)",
    "after addr: t",
    "after addr: other cmd",
    "command whole",
    "after addr: not selected",
    "(calibration: an empty region)",
];

/// per category: sampled instructions, sampled events, all calls, all bytes offered, all yes, reads inside
pub static mut ACC: [[u64; 6]; N] = [[0; 6]; N];
pub static mut READS: u64 = 0;
pub static mut TOPS: u64 = 0;
pub static mut DOUBLE: bool = false;
/// per engine: sampled instructions, sampled calls, reads inside, bytes offered (sampled), calls by path (9 paths: see `Regex::path`, 8 the fused loop), and of the instructions those of address calls
pub static mut ENG: Vec<[u64; 21]> = Vec::new();
/// the engine of the call being made
pub static mut CUR: usize = 0;
const SUBS: [&str; 7] = ["grown (whole)", "anchored seq", "starts (literal start)", "inner text", "seq at literal start", "DFA after literal start", "exec_eng (no literal start)"];
/// per part of `Regex::exec` and where the call is from (address, s): instructions, reads inside
pub static mut SUB: [[[u64; 2]; 3]; 7] = [[[0; 2]; 3]; 7];
#[inline(never)]
pub fn sub(c: usize, a: (u64, u64), b: (u64, u64)) {
    unsafe {
        let w = (b.0 - a.0).saturating_sub(OVH * (b.1 - a.1));
        let x = CTX.min(2) as usize;
        SUB[c][x][0] += w;
        SUB[c][x][1] += b.1 - a.1;
        if CUR == usize::MAX {
            return;
        }
        let v = &mut *std::ptr::addr_of_mut!(ENG);
        if v.len() <= CUR {
            v.resize(CUR + 1, [0; 21]);
        }
        v[CUR][14 + c] += w;
    }
}
pub static mut OVH: u64 = 0;
pub static mut ON: bool = false;
pub static mut PERIOD: u64 = 16;
static mut H: u64 = 0x9e3779b97f4a7c15;
/// where a regex call is made from: 0 an address, 1 an `s`
pub static mut CTX: u8 = 0;
pub static mut T0: (u64, u64) = (0, 0);
pub static mut OPEN_CMD: Option<(u64, u64)> = None;
pub static mut OPEN_AFTER: Option<((u64, u64), usize)> = None;

/// closes the regions still open (the command before, what came after its address); the reading if one was taken
#[inline(always)]
pub fn close() -> Option<(u64, u64)> {
    unsafe {
        if OPEN_CMD.is_none() && OPEN_AFTER.is_none() {
            return None;
        }
        let m = mark();
        if let Some(a) = OPEN_CMD.take() {
            add(CMD, a, m);
        }
        if let Some((a, c)) = OPEN_AFTER.take() {
            add(c, a, m);
        }
        Some(m)
    }
}
/// at the top of a command: closes the one before, and opens this one if it is sampled
#[inline(always)]
pub fn top() -> Option<(u64, u64)> {
    let m = close();
    if pick() {
        let m = m.unwrap_or_else(mark);
        unsafe { OPEN_CMD = Some(m) };
        let c = mark();
        add(CAL, m, c);
        Some(c)
    } else {
        None
    }
}

#[inline(never)]
fn raw() -> u64 {
    let mut b = [0u64; 2];
    unsafe {
        syscall(186, 1i32, b.as_mut_ptr(), 16usize);
    }
    b[0]
}
/// a reading: (instructions, reads so far)
#[inline(always)]
pub fn mark() -> (u64, u64) {
    unsafe {
        READS += 1;
        (raw(), READS)
    }
}
#[inline(always)]
pub fn add(cat: usize, a: (u64, u64), b: (u64, u64)) {
    unsafe {
        let w = (b.0 - a.0).saturating_sub(OVH * (b.1 - a.1));
        ACC[cat][0] += w;
        ACC[cat][1] += 1;
        ACC[cat][5] += b.1 - a.1;
    }
}
#[inline(always)]
pub fn count(cat: usize, bytes: usize, yes: bool) {
    unsafe {
        ACC[cat][2] += 1;
        ACC[cat][3] += bytes as u64;
        ACC[cat][4] += yes as u64;
    }
}
#[inline(never)]
pub fn eng(e: usize, path: u8, a: (u64, u64), b: (u64, u64), bytes: u64) {
    unsafe {
        let v = &mut *std::ptr::addr_of_mut!(ENG);
        if v.len() <= e {
            v.resize(e + 1, [0; 21]);
        }
        let w = (b.0 - a.0).saturating_sub(OVH * (b.1 - a.1));
        let r = &mut v[e];
        r[0] += w;
        r[1] += 1;
        r[2] += b.1 - a.1;
        r[3] += bytes;
        r[4 + path as usize] += 1;
        if CTX == 0 && path != 8 {
            r[13] += w;
        }
    }
}
pub fn report_subs() {
    unsafe {
        let ex = ACC[CAL][0] as f64 / ACC[CAL][5].max(1) as f64;
        eprintln!("| part of Regex::exec | G addr | G s | G chain unions |");
        eprintln!("|---|---|---|---|");
        for c in 0..7 {
            let f = |x: usize| (SUB[c][x][0] as f64 - ex * SUB[c][x][1] as f64) * PERIOD as f64 / 1e9;
            eprintln!("| {} | {:.3} | {:.3} | {:.3} |", SUBS[c], f(0), f(1), f(2));
        }
    }
}
/// per engine, to the file `SEDES_ICNT_ENG` (tab-separated): index, est. instructions (all, of address calls), sampled calls, bytes per call, calls by path, M, I, text
pub fn report_engines(texts: &[(usize, Vec<u8>, bool, bool)]) {
    let Ok(path) = std::env::var("SEDES_ICNT_ENG") else { return };
    use std::io::Write;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    unsafe {
        let ex = ACC[CAL][0] as f64 / ACC[CAL][5].max(1) as f64;
        let v = &*std::ptr::addr_of!(ENG);
        writeln!(f, "idx\test\testaddr\tcalls\tbytes_per_call\tgrown\tpre\tseq\teng\tgrown_br\tpre_br\tseq_br\teng_br\tfused\ti_grown\ti_aseq\ti_starts\ti_inner\ti_seqat\ti_dfa_pre\ti_eng\tM\tI\ttext").unwrap();
        for (i, t, m, ic) in texts {
            let r = v.get(*i).copied().unwrap_or([0; 21]);
            let w = (r[0] as f64 - ex * r[2] as f64) * PERIOD as f64;
            let wa = r[13] as f64 * PERIOD as f64;
            write!(f, "{}\t{:.0}\t{:.0}\t{}\t{:.0}", i, w, wa, r[1], r[3] as f64 / r[1].max(1) as f64).unwrap();
            for k in 4..13 {
                write!(f, "\t{}", r[k]).unwrap();
            }
            for k in 14..21 {
                write!(f, "\t{}", r[k] * PERIOD).unwrap();
            }
            write!(f, "\t{}\t{}\t", *m as u8, *ic as u8).unwrap();
            for &b in t.iter() {
                match b {
                    b'\n' => f.write_all(b"\\n").unwrap(),
                    b'\t' => f.write_all(b"\\t").unwrap(),
                    b'\\' => f.write_all(b"\\\\").unwrap(),
                    _ => f.write_all(&[b]).unwrap(),
                }
            }
            writeln!(f).unwrap();
        }
    }
}
/// `SEDES_ICNT_DUMP=E:K`: the buffer of the K-th call of engine E, to `icnt-dump.E.K`
pub static mut DUMP: (usize, u64) = (usize::MAX, 0);
#[inline(always)]
pub fn dump(e: usize, buf: &[u8]) {
    unsafe {
        if e == DUMP.0 {
            DUMP.1 -= 1;
            if DUMP.1 == 0 {
                std::fs::write(format!("icnt-dump.{}", e), buf).unwrap();
                DUMP.0 = usize::MAX;
            }
        }
    }
}
/// whether the command about to run is sampled
#[inline(always)]
pub fn pick() -> bool {
    unsafe {
        TOPS += 1;
        let mut x = H;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        H = x;
        ON = x.wrapping_mul(0x2545f4914f6cdd1d) >> 40 & (PERIOD - 1) == 0;
        ON
    }
}

pub fn start() {
    unsafe {
        PERIOD = std::env::var("SEDES_ICNT").ok().and_then(|v| v.parse().ok()).unwrap_or(16u64).next_power_of_two();
        DOUBLE = std::env::var_os("SEDES_ICNT_DOUBLE").is_some();
        if let Ok(v) = std::env::var("SEDES_ICNT_DUMP") {
            let mut it = v.split(':').map(|x| x.parse::<u64>().unwrap());
            DUMP = (it.next().unwrap() as usize, it.next().unwrap());
        }
        let mut m = u64::MAX;
        for _ in 0..256 {
            let a = raw();
            let b = raw();
            m = m.min(b - a);
        }
        OVH = m;
        T0 = mark();
    }
}

pub fn report() {
    unsafe {
        let end = mark();
        let total = (end.0 - T0.0).saturating_sub(OVH * (end.1 - T0.1));
        let p = PERIOD as f64;
        // the excess of a read in the run over the calibrated cost, per read
        let ex = ACC[CAL][0] as f64 / ACC[CAL][5].max(1) as f64;
        let total = total as f64 - ex * (end.1 - T0.1) as f64;
        eprintln!("## icnt: period {}, read cost {} + {:.1} instr, reads {}, run total (reads taken off) {:.3} G", PERIOD, OVH, ex, READS, total / 1e9);
        eprintln!("commands {} sampled {}", TOPS, ACC[CMD][1]);
        eprintln!("| category | est. G instr | % of total | sampled | calls | yes | MB offered | instr/call |");
        eprintln!("|---|---|---|---|---|---|---|---|");
        for c in 0..N {
            let a = ACC[c];
            if a[1] == 0 && a[2] == 0 {
                continue;
            }
            let w = a[0] as f64 - ex * a[5] as f64;
            let est = w * p;
            let ipc = if a[1] > 0 { w / a[1] as f64 } else { 0.0 };
            eprintln!(
                "| {} | {:.3} | {:.2} | {} | {} | {} | {:.1} | {:.0} |",
                NAMES[c],
                est / 1e9,
                100.0 * est / total,
                a[1],
                a[2],
                a[4],
                a[3] as f64 / 1048576.0,
                ipc
            );
        }
    }
}
