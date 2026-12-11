//! The interpreter, after GNU sed 4.10 execute.c: same order of effects.

use crate::regex::seq::{find_byte, Tried};
#[allow(unused_imports)]
use crate::regex::Regex;
use crate::regex::{Mode, Occ, Regs};
#[allow(unused_imports)]
use crate::runs::{Runs, NONE};
use crate::script::*;
use memchr::memchr;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::mem::ManuallyDrop;
use std::os::fd::FromRawFd;

pub struct Config {
    pub quiet: bool,
    pub separate: bool,
    pub unbuffered: bool,
    pub delim: u8,
    pub line_len: i64,
}

#[derive(Default)]
struct Line {
    buf: Vec<u8>,
    off: usize,
    chomped: bool,
}
impl Line {
    fn act(&self) -> &[u8] {
        &self.buf[self.off..]
    }
    fn clear(&mut self) {
        self.buf.clear();
        self.off = 0;
    }
    /// What was cut off the front stays in the buffer as room for the
    /// front to grow into, but not more of it than there is text: a
    /// script that takes from the front and adds at the end (`$!N;P;D`)
    /// would keep all it has ever read.  Moving the text down costs no
    /// more than the cuts that made the room.
    #[inline]
    fn cut_front(&mut self, n: usize) {
        self.off += n;
        if self.off > self.buf.len() - self.off {
            self.buf.copy_within(self.off.., 0);
            self.buf.truncate(self.buf.len() - self.off);
            self.off = 0;
        }
    }
}

struct Stream {
    f: ManuallyDrop<File>,
    buf: Vec<u8>,
    direct: bool,
}
impl Stream {
    fn flush(&mut self) {
        if !self.buf.is_empty() {
            if self.f.write_all(&self.buf).is_err() {
                std::process::exit(4);
            }
            self.buf.clear();
        }
    }
    fn put(&mut self, b: &[u8]) {
        self.buf.extend_from_slice(b);
        if self.buf.len() >= 1 << 16 || self.direct {
            self.flush();
        }
    }
}

struct Out {
    stream: usize,
    missing_newline: bool,
}

struct Input {
    files: Vec<String>,
    next: usize,
    fp: Option<ManuallyDrop<File>>,
    owned: bool,
    seekable: bool,
    buf: Vec<u8>,
    pos: usize,
    end: usize,
    eof: bool,
    line_number: u64,
    bad_count: u32,
    reset_at_next_file: bool,
    name: String,
    unbuffered: bool,
}

impl Input {
    fn fill(&mut self) -> bool {
        if self.eof || self.fp.is_none() {
            return false;
        }
        self.pos = 0;
        self.end = 0;
        let want = if self.unbuffered && !self.seekable { 1 } else { self.buf.len() };
        loop {
            match self.fp.as_mut().unwrap().read(&mut self.buf[..want]) {
                Ok(0) => {
                    self.eof = true;
                    return false;
                }
                Ok(n) => {
                    self.end = n;
                    return true;
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    eprintln!("sedes: read error on {}: {}", self.name, e);
                    std::process::exit(4);
                }
            }
        }
    }
    fn closedown(&mut self) {
        if let Some(mut f) = self.fp.take() {
            if self.seekable && self.pos < self.end {
                let _ = f.seek(SeekFrom::Current(-((self.end - self.pos) as i64)));
            }
            if self.owned {
                unsafe { ManuallyDrop::drop(&mut f) };
            }
        }
        self.pos = 0;
        self.end = 0;
        self.eof = false;
    }
    fn open_next(&mut self) {
        let name = self.files[self.next].clone();
        self.next += 1;
        self.pos = 0;
        self.end = 0;
        self.eof = false;
        self.name = name.clone();
        if name == "-" {
            self.fp = Some(ManuallyDrop::new(unsafe { File::from_raw_fd(0) }));
            self.owned = false;
        } else {
            match File::open(&name) {
                Ok(f) => {
                    self.fp = Some(ManuallyDrop::new(f));
                    self.owned = true;
                }
                Err(e) => {
                    let m = e.to_string();
                    let m = m.split(" (os error").next().unwrap_or("").to_string();
                    eprintln!("sedes: can't read {}: {}", name, m);
                    self.bad_count += 1;
                    self.fp = None;
                    return;
                }
            }
        }
        self.seekable = self.fp.as_mut().unwrap().seek(SeekFrom::Current(0)).is_ok();
    }
    /// read_file_line: false when the file gives nothing more
    fn read_line(&mut self, line: &mut Line, delim: u8) -> bool {
        let mut got = false;
        loop {
            if self.pos < self.end {
                let s = &self.buf[self.pos..self.end];
                if let Some(i) = memchr(delim, s) {
                    line.buf.extend_from_slice(&s[..i]);
                    self.pos += i + 1;
                    return true;
                }
                line.buf.extend_from_slice(s);
                got = true;
                self.pos = self.end;
            }
            if !self.fill() {
                if got {
                    line.chomped = false;
                }
                return got;
            }
        }
    }
    fn last_file_with_data(&mut self) -> bool {
        loop {
            self.closedown();
            if self.next >= self.files.len() {
                return true;
            }
            self.open_next();
            if self.fp.is_some() && self.fill() {
                return false;
            }
        }
    }
    fn test_eof(&mut self, separate: bool) -> bool {
        if self.pos < self.end {
            return false;
        }
        if self.fp.is_none() || !self.fill() {
            return separate || self.last_file_with_data();
        }
        false
    }
}

enum Ap {
    Text(usize),
    File(usize),
}

pub struct Exec<'a> {
    sc: &'a mut Script,
    cfg: Config,
    line: Line,
    hold: Line,
    accum: Vec<u8>,
    input: Input,
    streams: Vec<Stream>,
    outs: Vec<Out>, // 0: the output; 1..: w files in script order
    range: Vec<(u8, u64)>,
    replaced: bool,
    append: Vec<Ap>,
    regs: Regs,
    /// what is remembered about the pattern space as it is now: told of every change
    occ: Occ,
    last_site: Option<usize>,
    pub runs: Runs,
    hot: Vec<Hot>,
    /// the matches of `s///g` after the first go through `subst_fused`
    fuse_on: bool,
}

/// What the interpreter reads of a command before it does anything: a
/// long script has its commands all over memory, and most of what is
/// executed is an address that does not match, a jump, or a `t`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Hot {
    op: u8,
    /// 0: no address; 1: one regex, of the site `site`; 2: anything else;
    /// 3: one regex that the command's own implies (`Exec::implied`)
    addr: u8,
    bang: bool,
    /// `Runs::kind`
    chain: u8,
    site: u32,
    /// where a jump goes: past the labels and the `}` that stand there
    j: u32,
    /// the command after this one, past labels and `}` likewise
    next: u32,
}
/// How many times at most an implied address that has said yes is then not asked.
const IMPLIED_MOST: u64 = 63;
use crate::regex::{SEQ_CAND, SEQ_DEBT as FUSE_DEBT, SEQ_SLACK as FUSE_SLACK};
const OP_OTHER: u8 = 0;
const OP_JUMP: u8 = 1;
const OP_T: u8 = 2;
const OP_S: u8 = 3;

fn hot_of(sc: &Script, runs: &Runs) -> Vec<Hot> {
    let n = sc.cmds.len();
    // the first command at or after `pc` that does something
    let mut real = vec![n as u32; n + 1];
    for pc in (0..n).rev() {
        let c = &sc.cmds[pc];
        let nop = matches!(c.kind, Kind::Label | Kind::EndBlock) && c.a1.is_none() && !c.bang;
        real[pc] = if nop { real[pc + 1] } else { pc as u32 };
    }
    (0..n)
        .map(|pc| {
            let c = &sc.cmds[pc];
            let (addr, site) = match (&c.a1, &c.a2) {
                (None, _) => (0, 0),
                // (1 and 3: a regex of its own; the empty regex, the last one used, is asked as any other address)
                (Some(Addr::Regex(s)), None) if sc.sites[*s].engine.is_some() => (if c.implied { 3 } else { 1 }, *s as u32),
                _ => (2, 0),
            };
            let (op, j) = match &c.kind {
                Kind::Block(j) | Kind::B(j) => (OP_JUMP, real[*j]),
                Kind::T(j) => (OP_T, real[*j]),
                Kind::S(_) => (OP_S, 0),
                _ => (OP_OTHER, 0),
            };
            Hot { op, addr, bang: c.bang, chain: runs.kind(pc), site, j, next: real[pc + 1] }
        })
        .collect()
}

const R_INACTIVE: u8 = 0;
const R_ACTIVE: u8 = 1;
const R_CLOSED: u8 = 2;

fn die(m: &str, code: i32) -> ! {
    eprintln!("sedes: {}", m);
    std::process::exit(code);
}

impl<'a> Exec<'a> {
    pub fn new(sc: &'a mut Script, cfg: Config, files: Vec<String>) -> Exec<'a> {
        let mut streams = vec![
            Stream { f: ManuallyDrop::new(unsafe { File::from_raw_fd(1) }), buf: Vec::new(), direct: false },
            Stream { f: ManuallyDrop::new(unsafe { File::from_raw_fd(2) }), buf: Vec::new(), direct: true },
        ];
        let mut outs = vec![Out { stream: 0, missing_newline: false }];
        for name in &sc.wfiles {
            let stream = if name == b"/dev/stdout" {
                0
            } else if name == b"/dev/stderr" {
                1
            } else {
                use std::os::unix::ffi::OsStrExt;
                let path = std::ffi::OsStr::from_bytes(name);
                match File::create(path) {
                    Ok(f) => {
                        streams.push(Stream { f: ManuallyDrop::new(f), buf: Vec::new(), direct: false });
                        streams.len() - 1
                    }
                    Err(e) => die(&format!("couldn't open file {}: {}", String::from_utf8_lossy(name), e), 4),
                }
            };
            outs.push(Out { stream, missing_newline: false });
        }
        let n = sc.cmds.len();
        #[allow(unused_mut)]
        let mut runs = Runs::new(sc);
        #[cfg(feature = "prof")]
        if unsafe { crate::regex::PROF_REP } == 6 {
            for a in runs.at.iter_mut() {
                a.0 = NONE;
            }
        }
        let files = if files.is_empty() { vec!["-".to_string()] } else { files };
        let unbuffered = cfg.unbuffered;
        let hot = hot_of(sc, &runs);
        Exec {
            hot,
            sc,
            cfg,
            line: Line { chomped: true, ..Default::default() },
            hold: Line { chomped: true, ..Default::default() },
            accum: Vec::new(),
            input: Input {
                files,
                next: 0,
                fp: None,
                owned: false,
                seekable: false,
                buf: vec![0; 1 << 16],
                pos: 0,
                end: 0,
                eof: false,
                line_number: 0,
                bad_count: 0,
                reset_at_next_file: true,
                name: String::new(),
                unbuffered,
            },
            streams,
            outs,
            range: vec![(R_INACTIVE, 0); n],
            replaced: false,
            append: Vec::new(),
            regs: Vec::new(),
            occ: Occ::new(),
            last_site: None,
            fuse_on: crate::regex::seq_fuse(),
            runs,
        }
    }

    fn flush_all(&mut self) {
        for s in self.streams.iter_mut() {
            s.flush();
        }
    }

    fn missing_newline(&mut self, o: usize) {
        if self.outs[o].missing_newline {
            let s = self.outs[o].stream;
            self.streams[s].put(&[self.cfg.delim]);
            self.outs[o].missing_newline = false;
        }
    }
    fn after_write(&mut self, o: usize) {
        if self.cfg.unbuffered {
            let s = self.outs[o].stream;
            self.streams[s].flush();
        }
    }
    fn output_text(&mut self, text: &[u8], nl: bool, o: usize) {
        self.missing_newline(o);
        let s = self.outs[o].stream;
        self.streams[s].put(text);
        if nl {
            self.streams[s].put(&[self.cfg.delim]);
        } else {
            self.outs[o].missing_newline = true;
        }
        self.after_write(o);
    }
    /// output_line of (a prefix of) the pattern space
    fn output_ps(&mut self, upto: Option<usize>, o: usize) {
        self.missing_newline(o);
        let s = self.outs[o].stream;
        let a = &self.line.buf[self.line.off..];
        let (text, nl) = match upto {
            Some(n) => (&a[..n], true),
            None => (a, self.line.chomped),
        };
        let st = &mut self.streams[s];
        st.buf.extend_from_slice(text);
        if nl {
            st.buf.push(self.cfg.delim);
        } else {
            self.outs[o].missing_newline = true;
        }
        if st.buf.len() >= 1 << 16 || st.direct || self.cfg.unbuffered {
            st.flush();
        }
    }

    fn print_file(&mut self, name: &[u8]) {
        use std::os::unix::ffi::OsStrExt;
        if let Ok(mut f) = File::open(std::ffi::OsStr::from_bytes(name)) {
            let mut b = Vec::new();
            let _ = f.read_to_end(&mut b);
            self.streams[0].put(&b);
        }
    }

    fn dump_append(&mut self) {
        self.missing_newline(0);
        let q = std::mem::take(&mut self.append);
        for a in &q {
            match a {
                Ap::Text(i) => {
                    if let Kind::A(Some(t)) = &self.sc.cmds[*i].kind {
                        self.streams[0].buf.extend_from_slice(t);
                    }
                }
                Ap::File(i) => {
                    let name = match &self.sc.cmds[*i].kind {
                        Kind::R(n, _) => n.clone(),
                        _ => unreachable!(),
                    };
                    self.print_file(&name);
                }
            }
        }
        self.streams[0].put(b"");
        self.after_write(0);
    }

    fn read_pattern_space(&mut self, append: bool) -> bool {
        #[cfg(feature = "prof")]
        let _ph = Phase(crate::count::phase(7));
        if !self.append.is_empty() {
            self.dump_append();
        }
        self.replaced = false;
        // (a line appended changes nothing of what is known of the pattern space)
        if !append {
            self.occ.changed();
            self.line.clear();
        } else {
            self.occ.grown = true;
        }
        self.line.chomped = true;
        loop {
            if self.input.fp.is_some() && self.input.read_line(&mut self.line, self.cfg.delim) {
                break;
            }
            self.input.closedown();
            if self.input.next >= self.input.files.len() {
                return false;
            }
            if self.input.reset_at_next_file {
                self.input.line_number = 0;
                self.hold.clear();
                // reset_addresses: a range from line 0 is open before the first line
                for (r, c) in self.range.iter_mut().zip(self.sc.cmds.iter()) {
                    *r = (if matches!(c.a1, Some(Addr::Num(0))) { R_ACTIVE } else { R_INACTIVE }, 0);
                }
                self.input.reset_at_next_file = self.cfg.separate;
            }
            self.input.open_next();
        }
        self.input.line_number += 1;
        true
    }

    fn match_regex(&mut self, site: usize, from: usize, regsize: usize) -> bool {
        #[cfg(feature = "prof")]
        let _ph = Phase(crate::count::phase(5));
        // (a regex of its own, its groups as asked: the commonest; the rest is `resolve_site`)
        let e = match self.sc.sites[site] {
            Site { engine: Some(e), no_sub } if !no_sub || regsize == 0 => {
                self.last_site = Some(site);
                e
            }
            _ => self.resolve_site(site, regsize),
        };
        let mode = match regsize {
            0 => Mode::Bool,
            1 => Mode::Span,
            _ => Mode::Caps,
        };
        #[cfg(feature = "prof")]
        {
            let on = unsafe { CMD_ON };
            let t0 = if on { Regex::prof_ticks() } else { 0 };
            let r = self.sc.engines[e].exec(&self.line.buf[self.line.off..], from, mode, &mut self.regs, &mut self.occ);
            if on {
                unsafe {
                    CMD_SEARCH.0 += Regex::prof_ticks() - t0;
                    CMD_SEARCH.1 += 1;
                }
            }
            unsafe {
                // SEDES_DOUBLE=miss|bool|span|caps: that kind of call is made twice (what it costs)
                if PROF_DOUBLE == 0 {
                    PROF_DOUBLE = match std::env::var("SEDES_DOUBLE").as_deref() { Ok("miss") => 2, Ok("bool") => 3, Ok("span") => 4, Ok("caps") => 5, Ok("miss0") => 10, Ok("miss1") => 11, Ok("miss2") => 12, Ok("hit2") => 13, _ => 1 };
                }
                let k = if !r { 2 } else { 3 + mode as u8 };
                PROF_KIND[k as usize] += 1;
                let k2 = if !r { 10 + self.sc.engines[e].kind() } else if self.sc.engines[e].kind() == 2 { 13 } else { 0 };
                if k == PROF_DOUBLE || k2 == PROF_DOUBLE {
                    self.sc.engines[e].exec(&self.line.buf[self.line.off..], from, mode, &mut self.regs, &mut self.occ);
                }
            }
            unsafe {
                PROF_LEN += (self.line.buf.len() - self.line.off) as u64;
                if r {
                    let k = std::cmp::min(PROF_RUN, 63) as usize;
                    PROF_RUNS[k] += PROF_RUN;
                    PROF_RUN = 0;
                } else {
                    PROF_RUN += 1;
                }
            }
            if self.runs.armed {
                self.runs.armed = false;
                if r {
                    self.runs.hit();
                }
            }
            return r;
        }
        #[cfg(not(feature = "prof"))]
        {
            #[cfg(feature = "icnt")]
            let path = self.sc.engines[e].path(mode, &self.occ);
            #[cfg(feature = "icnt")]
            crate::icnt::dump(e, &self.line.buf[self.line.off..]);
            #[cfg(feature = "icnt")]
            unsafe {
                crate::icnt::CUR = e
            };
            #[cfg(feature = "icnt")]
            let ic = if unsafe { crate::icnt::ON } { Some(crate::icnt::mark()) } else { None };
            let r = self.sc.engines[e].exec(&self.line.buf[self.line.off..], from, mode, &mut self.regs, &mut self.occ);
            #[cfg(feature = "icnt")]
            if let Some(a) = ic {
                let m = crate::icnt::mark();
                crate::icnt::add(if unsafe { crate::icnt::CTX } == 0 { crate::icnt::E_ADDR } else { crate::icnt::E_S }, a, m);
                crate::icnt::eng(e, path, a, m, (self.line.buf.len() - self.line.off) as u64);
            }
            if self.runs.armed {
                self.runs.armed = false;
                if r {
                    self.runs.hit();
                }
            }
            r
        }
    }

    /// The regex address of a command (`Hot::addr` 1 and 3): a site with a
    /// regex of its own, asked yes or no from the start of the pattern space.
    /// What `match_regex` does besides is known not to be needed here: no
    /// empty regex to resolve, no groups to check, no mode to choose.
    #[inline(always)]
    fn match_addr(&mut self, site: usize) -> bool {
        #[cfg(any(feature = "prof", feature = "icnt"))]
        return self.match_regex(site, 0, 0);
        #[cfg(not(any(feature = "prof", feature = "icnt")))]
        {
            let e = match self.sc.sites[site].engine {
                Some(e) => e,
                None => unreachable!(),
            };
            self.last_site = Some(site);
            let r = self.sc.engines[e].exec_addr(&self.line.buf[self.line.off..], &mut self.regs, &mut self.occ);
            if self.runs.armed {
                self.runs.armed = false;
                if r {
                    self.runs.hit();
                }
            }
            r
        }
    }

    /// (see `match_regex`) the engine a site asks: the empty regex is the
    /// last one used; a regex an address compiled without groups is checked
    /// once against what a replacement asks of it
    #[cold]
    #[inline(never)]
    fn resolve_site(&mut self, site: usize, regsize: usize) -> usize {
        let site = match self.sc.sites[site].engine {
            Some(_) => {
                self.last_site = Some(site);
                site
            }
            None => match self.last_site {
                Some(s) => s,
                None => {
                    self.flush_all();
                    die("no previous regular expression", 1)
                }
            },
        };
        let st = &mut self.sc.sites[site];
        let e = st.engine.unwrap();
        if st.no_sub && regsize > 0 {
            if self.sc.engines[e].nsub < regsize - 1 {
                self.flush_all();
                die(&format!("invalid reference \\{} on 's' command's RHS", regsize - 1), 1);
            }
            st.no_sub = false;
        }
        e
    }

    fn match_an_address(&mut self, cmd: usize, second: bool) -> bool {
        let c = &self.sc.cmds[cmd];
        let a = if second { c.a2.as_ref().unwrap() } else { c.a1.as_ref().unwrap() };
        let l = self.input.line_number;
        match *a {
            Addr::Null => true,
            Addr::Regex(s) => self.match_regex(s, 0, 0),
            Addr::NumMod(n, step) => l >= n && (l - n) % step == 0,
            Addr::Step(_) | Addr::StepMod(_) => self.range[cmd].1 <= l,
            Addr::Last => self.input.test_eof(self.cfg.separate),
            Addr::Num(n) => n == l,
        }
    }

    /// The address of the command `cmd`, a regex that the regex of the
    /// command itself (an `s`) implies: "selected" without asking is
    /// always right, since the `s` does nothing where its regex does not
    /// match.  Asking pays where the address mostly says no (it is the
    /// cheaper of the two to say it), and is wasted where it says yes.
    ///
    /// So it is asked, and every yes doubles the number of times it is
    /// then not asked (up to `IMPLIED_MOST`); a no ends that.  After
    /// `IMPLIED_MOST` noes one after the other the command is run as
    /// written, its address asked every time and nothing counted (the
    /// interpreter's loop reads it as any regex address); there
    /// `do_subst` sees the times the address says yes, and after
    /// `IMPLIED_MOST` of them the command comes back here.
    ///
    /// The state is kept where a range has its state, which this command
    /// has not: the times left not to ask (from bit 32), the times after
    /// the next yes (16 bits), the noes one after the other (from bit 16).
    #[inline(never)]
    fn implied(&mut self, cmd: usize, site: usize) -> bool {
        let st = self.range[cmd].1;
        if st >> 32 != 0 {
            self.range[cmd].1 = st - (1 << 32);
            return true;
        }
        let r = self.match_addr(site);
        self.range[cmd].1 = if r {
            let b = ((st & 0xffff) * 2 + 1).min(IMPLIED_MOST);
            b << 32 | b
        } else {
            let noes = (st >> 16 & 0xffff) + 1;
            if noes >= IMPLIED_MOST {
                self.hot[cmd].addr = 1;
                if let Kind::S(s) = &mut self.sc.cmds[cmd].kind {
                    s.asked = 1;
                }
                0
            } else {
                noes << 16
            }
        };
        r
    }
    /// (see `implied`) the address of `cmd`, asked every time, has said yes
    #[cold]
    fn implied_yes(&mut self, cmd: usize) {
        if let Kind::S(s) = &mut self.sc.cmds[cmd].kind {
            s.asked += 1;
            if s.asked as u64 > IMPLIED_MOST {
                s.asked = 0;
                self.hot[cmd].addr = 3;
                self.range[cmd].1 = 0;
            }
        }
    }

    fn match_address(&mut self, cmd: usize) -> bool {
        let c = &self.sc.cmds[cmd];
        if c.a1.is_none() {
            return true;
        }
        if c.a2.is_none() {
            // (`$` and a line number alone are asked here; a line with input after it in the buffer is not the last)
            return match c.a1 {
                Some(Addr::Num(n)) => n == self.input.line_number,
                Some(Addr::Last) if self.input.pos < self.input.end => false,
                _ => self.match_an_address(cmd, false),
            };
        }
        let l = self.input.line_number;
        if self.range[cmd].0 != R_ACTIVE {
            if let Some(Addr::Num(n)) = c.a1 {
                if self.range[cmd].0 == R_CLOSED || l < n {
                    return false;
                }
            } else if !self.match_an_address(cmd, false) {
                return false;
            }
            self.range[cmd].0 = R_ACTIVE;
            match *self.sc.cmds[cmd].a2.as_ref().unwrap() {
                Addr::Regex(_) => return true,
                Addr::Num(n) => {
                    if l >= n {
                        self.range[cmd].0 = R_CLOSED;
                    }
                    return l <= n || self.match_an_address(cmd, false);
                }
                Addr::Step(step) => {
                    self.range[cmd].1 = l.saturating_add(step);
                    return true;
                }
                Addr::StepMod(step) => {
                    self.range[cmd].1 = l.saturating_add(step - l % step);
                    return true;
                }
                _ => {}
            }
        }
        if let Some(Addr::Num(n)) = self.sc.cmds[cmd].a2 {
            if l >= n {
                self.range[cmd].0 = R_CLOSED;
            }
            return l <= n;
        }
        if self.match_an_address(cmd, true) {
            self.range[cmd].0 = R_CLOSED;
        }
        true
    }

    /// the replacement of the `s` command `cmd` for the match in `regs`, appended to `accum`
    #[inline]
    fn push_replacement(&mut self, cmd: usize) {
        let off = self.line.off;
        if let Kind::S(s) = &self.sc.cmds[cmd].kind {
            for r in &s.rep {
                match r {
                    Rep::Lit(l) => self.accum.extend_from_slice(l),
                    Rep::Group(i) => {
                        if *i < self.regs.len() {
                            let (so, eo) = self.regs[*i];
                            if so >= 0 && eo > so {
                                self.accum.extend_from_slice(&self.line.buf[off + so as usize..off + eo as usize]);
                            }
                        }
                    }
                }
            }
        }
    }

    /// The matches of the `s` command `cmd` from `start` on, where its
    /// regex is a decided sequence that begins with one byte (`seq.rs`):
    /// found and replaced in one loop, the regex engine not entered.
    /// What stands between the matches and their replacements are appended
    /// to `accum`, as `do_subst` does for one match; `start` is left where
    /// the next search would begin.  true: there is no further match to
    /// handle (none in the buffer, or the one asked for is replaced);
    /// false: `do_subst` goes on from `start` with the automaton (the
    /// regex is no such sequence, or the loop gave up).
    ///
    /// The loop gives up when the bytes it has read at places that were no
    /// match are more than the bytes it has passed (`SEQ_DEBT`): bytes
    /// that begin like a match and are none, one after the other, are the
    /// automaton's to read, which reads each byte once.
    #[inline(never)]
    fn subst_fused<const CAPS: bool>(&mut self, cmd: usize, start: &mut usize, count: &mut u64, numb: u64, global: bool) -> bool {
        // (an `s` with the empty regex has the regex of the moment: not looked at)
        let (site, known) = match &self.sc.cmds[cmd].kind {
            Kind::S(s) => (s.site, s.fuse),
            _ => unreachable!(),
        };
        let e = match self.sc.sites[site].engine {
            Some(e) if self.fuse_on || known == 1 => e,
            _ => return self.no_fuse(cmd),
        };
        let mut seq = match self.sc.engines[e].take_fuse() {
            Some(q) => q,
            None => return self.no_fuse(cmd),
        };
        if known == 0 {
            if let Kind::S(s) = &mut self.sc.cmds[cmd].kind {
                s.fuse = 1;
            }
        }

        #[cfg(feature = "prof")]
        let (t0, c0) = (Regex::prof_ticks(), *count);
        let off = self.line.off;
        let rep: &[Rep] = match &self.sc.cmds[cmd].kind {
            Kind::S(s) => &s.rep,
            _ => unreachable!(),
        };
        let buf = &self.line.buf[off..];
        let regs = &mut self.regs;
        if CAPS {
            regs.clear();
            regs.resize(seq.nsub as usize + 1, (-1, -1));
        }
        let accum = &mut self.accum;
        let begin = *start;
        // where the text not yet copied begins, and where the next match is looked for
        let mut from = begin;
        let mut look = begin;
        let mut debt = seq.owed();
        let first = seq.first;
        // how far the buffer has been passed
        let mut reach;
        let done = loop {
            let cand = match find_byte(buf, look, first) {
                Some(c) => c,
                None => {
                    reach = buf.len();
                    break true;
                }
            };
            reach = cand;
            match seq.attempt::<CAPS>(buf, cand, if CAPS { 0 } else { 1 }, regs) {
                Tried::End(eo) => {
                    #[cfg(debug_assertions)]
                    {
                        let mut r0 = Regs::new();
                        let want = self.sc.engines[e].exec(buf, from, if CAPS { Mode::Caps } else { Mode::Span }, &mut r0, &mut self.occ);
                        assert!(want && r0[0] == (cand as isize, eo as isize), "fused: the automaton has {:?}, the sequence {} to {}", r0.first(), cand, eo);
                        if CAPS {
                            assert_eq!(r0[1..], regs[1..], "fused: other groups");
                        }
                    }
                    if from < cand {
                        accum.extend_from_slice(&buf[from..cand]);
                    }
                    *count += 1;
                    from = eo;
                    look = eo;
                    reach = eo;
                    if *count >= numb {
                        for r in rep {
                            match r {
                                Rep::Lit(l) => accum.extend_from_slice(l),
                                Rep::Group(0) => accum.extend_from_slice(&buf[cand..eo]),
                                Rep::Group(i) => {
                                    if CAPS {
                                        let (so, eo) = regs[*i];
                                        if so >= 0 && eo > so {
                                            accum.extend_from_slice(&buf[so as usize..eo as usize]);
                                        }
                                    }
                                }
                            }
                        }
                        self.replaced = true;
                        if !global {
                            break true;
                        }
                    } else {
                        accum.extend_from_slice(&buf[cand..eo]);
                    }
                }
                Tried::No(i) => {
                    debt += (i + SEQ_CAND) as isize;
                    look = cand + 1;
                    // (`i`: the bytes read from `cand` on, the first not counted)
                    if debt * FUSE_DEBT.1 as isize > ((cand - begin) * FUSE_DEBT.0 + FUSE_SLACK) as isize {
                        // (no match begins before `look`: the search that follows goes on from there)
                        accum.extend_from_slice(&buf[from..look]);
                        from = look;
                        break false;
                    }
                }
                Tried::Never => {
                    reach = buf.len();
                    break true;
                }
                Tried::Unknown => {
                    accum.extend_from_slice(&buf[from..cand]);
                    from = cand;
                    break false;
                }
            }
        };
        #[cfg(debug_assertions)]
        if done && (global || *count < numb) {
            let mut r0 = Regs::new();
            assert!(!self.sc.engines[e].exec(buf, from, Mode::Span, &mut r0, &mut self.occ), "fused: the automaton has a match more, {:?}", r0);
        }
        seq.settle(debt, reach - begin, !done);
        *start = from;
        #[cfg(feature = "prof")]
        {
            let dt = Regex::prof_ticks() - t0;
            self.sc.engines[e].prof_add(*count - c0, dt, (from - begin) as u64);
            unsafe {
                CMD_SEARCH.2 += dt;
            }
        }
        self.sc.engines[e].put_fuse(seq);
        done
    }

    /// (the sequence of the `s` at `site`, which the loop has gone through before, gave up and waits)
    #[inline(never)]
    fn fuse_waits(&mut self, site: usize) -> bool {
        match self.sc.sites[site].engine {
            Some(e) => self.sc.engines[e].seq_waits(),
            None => false,
        }
    }

    #[cold]
    fn no_fuse(&mut self, cmd: usize) -> bool {
        if let Kind::S(s) = &mut self.sc.cmds[cmd].kind {
            s.fuse = 2;
        }
        false
    }

    // (in the loop of the cycle, as that is in `run`: said, since whether
    // the compiler does it of itself turns on small changes elsewhere,
    // and a cycle that is a call costs some 35 instructions more)
    #[inline(always)]
    fn do_subst(&mut self, cmd: usize) {
        #[cfg(feature = "prof")]
        let _ph = Phase(crate::count::phase(6));
        let (site, max_id, global, numb, print, outf, norep, fuse, asked) = match &self.sc.cmds[cmd].kind {
            Kind::S(s) => (s.site, s.max_id, s.global, s.numb, s.print, s.outf, s.rep.is_empty(), s.fuse, s.asked),
            _ => unreachable!(),
        };
        if asked != 0 {
            self.implied_yes(cmd);
        }
        let mut start = 0usize;
        let mut last_end = 0usize;
        let mut count = 0u64;
        let mut again = true;
        #[cfg(feature = "icnt")]
        let ic = if unsafe { crate::icnt::ON } { Some(crate::icnt::mark()) } else { None };
        let r0 = self.match_regex(site, 0, max_id + 1);
        #[cfg(feature = "icnt")]
        if let Some(a) = ic {
            crate::icnt::add(crate::icnt::S_SEARCH, a, crate::icnt::mark());
        }
        #[cfg(feature = "icnt")]
        crate::icnt::count(crate::icnt::S_SEARCH, self.line.buf.len() - self.line.off, r0);
        if !r0 {
            return;
        }
        let len = self.line.buf.len() - self.line.off;
        let mut shortcut = false;
        if norep && numb <= 1 {
            let (so, eo) = self.regs[0];
            if so == 0 && !global {
                self.replaced = true;
                self.line.cut_front(eo as usize);
                self.occ.changed();
                shortcut = true;
            } else if eo as usize == len {
                self.replaced = true;
                let n = self.line.off + so as usize;
                self.line.buf.truncate(n);
                self.occ.changed();
                shortcut = true;
            }
        }
        if !shortcut && !global && numb <= 1 {
            // One match replaced: the replacement is made first (it is
            // made of parts of the buffer), then the shorter of the two
            // sides of the match moves to meet it, the other stays where
            // it is.  The part before the match can only move if there
            // is room before it (what earlier commands cut off the front).
            let (so, eo) = (self.regs[0].0 as usize, self.regs[0].1 as usize);
            self.accum.clear();
            self.push_replacement(cmd);
            let r = self.accum.len();
            let off = self.line.off;
            let (a, e) = (off + so, off + eo);
            let buf = &mut self.line.buf;
            if so <= len - eo && e >= r + so {
                let noff = e - r - so;
                buf.copy_within(off..a, noff);
                buf[noff + so..e].copy_from_slice(&self.accum);
                self.line.off = noff;
                self.line.cut_front(0);
            } else {
                let m = eo - so;
                let old = buf.len();
                if r > m {
                    buf.resize(old + r - m, 0);
                    buf.copy_within(e..old, a + r);
                } else if r < m {
                    buf.copy_within(e..old, a + r);
                    buf.truncate(old - (m - r));
                }
                buf[a..a + r].copy_from_slice(&self.accum);
            }
            self.replaced = true;
            self.occ.changed();
        } else if !shortcut {
            self.accum.clear();
            let fuse_known = fuse == 1;
            let mut fuse = fuse != 2;
            loop {
                let offset = self.regs[0].0 as usize;
                let mut matched = self.regs[0].1 as usize - offset;
                let off = self.line.off;
                if start < offset {
                    self.accum.extend_from_slice(&self.line.buf[off + start..off + offset]);
                    start = offset;
                }
                if (matched > 0 || count == 0 || offset > last_end) && {
                    count += 1;
                    count >= numb
                } {
                    self.replaced = true;
                    self.push_replacement(cmd);
                    again = global;
                } else {
                    if matched == 0 {
                        if start < len {
                            matched = 1;
                        } else {
                            break;
                        }
                    }
                    self.accum.extend_from_slice(&self.line.buf[off + offset..off + offset + matched]);
                }
                start = offset + matched;
                last_end = self.regs[0].1 as usize;
                if !(again && start <= len) {
                    break;
                }
                if fuse {
                    // (the matches after the first: in one loop, where the regex is a sequence)
                    fuse = false;
                    let s0 = start;
                    // (a sequence that gave up waits: not so much as called)
                    #[cfg(feature = "icnt")]
                    let ic = if unsafe { crate::icnt::ON } { Some(crate::icnt::mark()) } else { None };
                    let done = if fuse_known && self.fuse_waits(site) {
                        false
                    } else if max_id == 0 {
                        self.subst_fused::<false>(cmd, &mut start, &mut count, numb, global)
                    } else {
                        self.subst_fused::<true>(cmd, &mut start, &mut count, numb, global)
                    };
                    #[cfg(feature = "icnt")]
                    if let Some(a) = ic {
                        let m = crate::icnt::mark();
                        crate::icnt::add(crate::icnt::S_FUSED, a, m);
                        crate::icnt::eng(self.sc.sites[site].engine.or(self.last_site.and_then(|s| self.sc.sites[s].engine)).unwrap_or(0), 8, a, m, 0);
                    }
                    if done {
                        break;
                    }
                    // (a sequence has no empty match: the last one ended where the search goes on)
                    if start != s0 {
                        last_end = start;
                    }
                }
                #[cfg(feature = "icnt")]
                let ic = if unsafe { crate::icnt::ON } { Some(crate::icnt::mark()) } else { None };
                let r1 = self.match_regex(site, start, max_id + 1);
                #[cfg(feature = "icnt")]
                if let Some(a) = ic {
                    crate::icnt::add(crate::icnt::S_SEARCH, a, crate::icnt::mark());
                }
                if !r1 {
                    break;
                }
            }
            let off = self.line.off;
            if start < len {
                self.accum.extend_from_slice(&self.line.buf[off + start..]);
            }
            std::mem::swap(&mut self.line.buf, &mut self.accum);
            self.occ.changed();
            self.line.off = 0;
            if count < numb {
                return;
            }
        }
        if print {
            self.output_ps(None, 0);
        }
        if let Some(f) = outf {
            self.output_ps(None, f + 1);
        }
    }

    fn do_list(&mut self, line_len: i64) {
        self.missing_newline(0);
        let mut o: Vec<u8> = Vec::new();
        let mut width: i64 = 0;
        for &c in &self.line.buf[self.line.off..] {
            let mut ob = [0u8; 4];
            let n;
            if (32..127).contains(&c) {
                ob[0] = c;
                if c == b'\\' {
                    ob[1] = b'\\';
                    n = 2;
                } else {
                    n = 1;
                }
            } else {
                ob[0] = b'\\';
                let e = match c {
                    7 => b'a',
                    8 => b'b',
                    12 => b'f',
                    b'\n' => b'n',
                    13 => b'r',
                    9 => b't',
                    11 => b'v',
                    _ => 0,
                };
                if e != 0 {
                    ob[1] = e;
                    n = 2;
                } else {
                    ob[1] = b'0' + (c >> 6);
                    ob[2] = b'0' + ((c >> 3) & 7);
                    ob[3] = b'0' + (c & 7);
                    n = 4;
                }
            }
            if 0 < line_len && line_len - n as i64 <= width {
                o.push(b'\\');
                o.push(self.cfg.delim);
                width = 0;
            }
            o.extend_from_slice(&ob[..n]);
            width += n as i64;
        }
        o.push(b'$');
        o.push(self.cfg.delim);
        self.streams[0].put(&o);
        self.after_write(0);
    }

    /// `runs` has sent chains out or let them in again: what their commands say of it
    #[cold]
    fn flips(&mut self) {
        while let Some(pc) = self.runs.flip.pop() {
            self.hot[pc as usize].chain = self.runs.kind(pc as usize);
        }
    }

    #[inline]
    fn tick(&mut self) {
        self.runs.tick();
        if !self.runs.flip.is_empty() {
            self.flips();
        }
    }

    /// one cycle; Some(status) to quit
    #[inline(always)]
    fn execute_program(&mut self) -> Option<i32> {
        // (time passes for the members `runs` lets be, if there are any)
        if self.runs.due != u64::MAX {
            self.tick();
        }
        let mut pc = 0;
        // (what every command needs, in 16 bytes: see `Hot`; one past the last ends the cycle)
        while let Some(&h) = self.hot.get(pc) {
            #[cfg(feature = "icnt")]
            let ic0 = crate::icnt::top();
            #[cfg(feature = "prof")]
            let t_top = if unsafe { CMD_ON } {
                let t = Regex::prof_ticks();
                cmd_close(t);
                unsafe { cmd_prof(pc)[0] += 1 };
                t
            } else {
                0
            };
            // (profile: SEDES_PROF_SECS ends a long run early, as if by q, so its counters are printed)
            #[cfg(feature = "prof")]
            unsafe {
                PROF_CMDS += 1;
                if PROF_CMDS & 0xffff == 0 {
                    let (t0, lim) = *PROF_LIMIT.get_or_insert_with(|| (std::time::Instant::now(), std::env::var("SEDES_PROF_SECS").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(f64::MAX)));
                    if t0.elapsed().as_secs_f64() > lim {
                        return Some(0);
                    }
                }
            }
            if h.chain != 0 {
                let x = self.replaced as usize;
                let m = h.chain >> x;
                if m & 1 != 0 || (m & 4 != 0 && self.runs.watching) {
                    #[cfg(feature = "icnt")]
                    unsafe {
                        crate::icnt::CTX = 2;
                        crate::icnt::CUR = usize::MAX;
                    }
                    let r = if x == 0 {
                        self.runs.enter::<0>(pc, &self.sc.engines, &self.line.buf[self.line.off..], &mut self.occ)
                    } else {
                        self.runs.enter::<1>(pc, &self.sc.engines, &self.line.buf[self.line.off..], &mut self.occ)
                    };
                    if !self.runs.flip.is_empty() {
                        self.flips();
                    }
                    #[cfg(feature = "prof")]
                    if unsafe { CMD_ON } {
                        unsafe { cmd_prof(pc)[2] += Regex::prof_ticks() - t_top };
                    }
                    if let Some((j, site)) = r {
                        self.last_site = Some(site);
                        pc = j;
                        continue;
                    }
                }
            }
            #[cfg(feature = "prof")]
            let t_addr = if unsafe { CMD_ON } { Regex::prof_ticks() } else { 0 };
            #[cfg(feature = "icnt")]
            let ia = ic0.map(|a| {
                let m = crate::icnt::mark();
                if h.chain != 0 {
                    crate::icnt::add(crate::icnt::CHAIN, a, m);
                }
                m
            });
            #[cfg(feature = "icnt")]
            unsafe {
                crate::icnt::CTX = 0
            };
            #[cfg(feature = "icnt")]
            if h.addr == 1 && unsafe { crate::icnt::DOUBLE } {
                // (what an address costs: it is asked once more, the answer thrown away)
                self.match_regex(h.site as usize, 0, 0);
            }
            let sel = match h.addr {
                0 => true,
                1 => self.match_addr(h.site as usize),
                3 => self.implied(pc, h.site as usize),
                _ => self.match_address(pc),
            };
            #[cfg(feature = "icnt")]
            if h.addr != 0 || ia.is_some() {
                use crate::icnt as I;
                let cat = match h.op {
                    OP_JUMP => if matches!(self.sc.cmds[pc].kind, Kind::Block(_)) { I::A_BLOCK } else { I::A_B },
                    OP_S => I::A_S,
                    OP_T => I::A_T,
                    _ => I::A_OTHER,
                };
                if h.addr != 0 {
                    I::count(cat, self.line.buf.len() - self.line.off, sel);
                }
                if let Some(a) = ia {
                    let m = I::mark();
                    if h.addr != 0 {
                        I::add(cat, a, m);
                    }
                    let b = if sel == h.bang {
                        I::B_NOSEL
                    } else {
                        match h.op {
                            OP_JUMP => I::B_JUMP,
                            OP_S => I::B_S,
                            OP_T => I::B_T,
                            _ => I::B_OTHER,
                        }
                    };
                    unsafe { I::OPEN_AFTER = Some((m, b)) };
                }
            }
            #[cfg(feature = "prof")]
            if unsafe { CMD_ON } {
                let t = Regex::prof_ticks();
                unsafe { cmd_prof(pc)[3] += t - t_addr };
                if sel != h.bang {
                    cmd_open(pc, t);
                }
            }
            if sel == h.bang {
                pc = h.next as usize;
                continue;
            }
            match h.op {
                OP_JUMP => {
                    // (a jump back is a round of some loop)
                    if (h.j as usize) <= pc {
                        self.tick();
                    }
                    pc = h.j as usize;
                    continue;
                }
                OP_S => {
                    #[cfg(feature = "icnt")]
                    let ic = if unsafe { crate::icnt::ON } { Some(crate::icnt::mark()) } else { None };
                    #[cfg(feature = "icnt")]
                    unsafe {
                        crate::icnt::CTX = 1
                    };
                    self.do_subst(pc);
                    #[cfg(feature = "icnt")]
                    if let Some(a) = ic {
                        crate::icnt::add(crate::icnt::S_ALL, a, crate::icnt::mark());
                    }
                    pc = h.next as usize;
                    continue;
                }
                OP_T => {
                    if self.replaced {
                        self.replaced = false;
                        if (h.j as usize) <= pc {
                            self.tick();
                        }
                        pc = h.j as usize;
                    } else {
                        pc = h.next as usize;
                    }
                    continue;
                }
                _ => {}
            }
            {
                match &self.sc.cmds[pc].kind {
                    Kind::A(_) => self.append.push(Ap::Text(pc)),
                    // (done above, from `h` alone)
                    Kind::Block(_) | Kind::B(_) | Kind::T(_) | Kind::S(_) => unreachable!(),
                    Kind::EndBlock | Kind::Label => {}
                    Kind::C(t) => {
                        if self.range[pc].0 != R_ACTIVE {
                            if let Some(t) = t {
                                let t = t.clone();
                                self.output_text(&t[..t.len() - 1], true, 0);
                            }
                        }
                        return None;
                    }
                    Kind::D => return None,
                    Kind::DD => match memchr(self.cfg.delim, self.line.act()) {
                        None => return None,
                        Some(i) => {
                            self.line.cut_front(i + 1);
                            self.occ.changed();
                            pc = 0;
                            continue;
                        }
                    },
                    Kind::G => {
                        self.occ.changed();
                        self.line.clear();
                        self.line.buf.extend_from_slice(&self.hold.buf[self.hold.off..]);
                        self.line.chomped = self.hold.chomped;
                    }
                    Kind::GG => {
                        self.occ.grown = true;
                        self.line.buf.push(self.cfg.delim);
                        self.line.buf.extend_from_slice(&self.hold.buf[self.hold.off..]);
                        self.line.chomped = self.hold.chomped;
                    }
                    Kind::H => {
                        self.hold.clear();
                        self.hold.buf.extend_from_slice(&self.line.buf[self.line.off..]);
                        self.hold.chomped = self.line.chomped;
                    }
                    Kind::HH => {
                        self.hold.buf.push(self.cfg.delim);
                        self.hold.buf.extend_from_slice(&self.line.buf[self.line.off..]);
                        self.hold.chomped = self.line.chomped;
                    }
                    Kind::I(t) => {
                        if let Some(t) = t {
                            let t = t.clone();
                            self.output_text(&t[..t.len() - 1], true, 0);
                        }
                    }
                    Kind::L(a) => {
                        let w = if *a == -1 { self.cfg.line_len } else { *a };
                        self.do_list(w);
                    }
                    Kind::N => {
                        if !self.cfg.quiet {
                            self.output_ps(None, 0);
                        }
                        if self.input.test_eof(self.cfg.separate) || !self.read_pattern_space(false) {
                            return None;
                        }
                    }
                    Kind::NN => {
                        self.line.buf.push(self.cfg.delim);
                        if self.input.test_eof(self.cfg.separate) || !self.read_pattern_space(true) {
                            self.line.buf.pop();
                            if !self.cfg.quiet {
                                self.output_ps(None, 0);
                            }
                            return None;
                        }
                    }
                    Kind::P => self.output_ps(None, 0),
                    Kind::PP => {
                        let i = memchr(self.cfg.delim, self.line.act());
                        self.output_ps(i, 0);
                    }
                    Kind::Q(code) => {
                        let code = *code;
                        if !self.cfg.quiet {
                            self.output_ps(None, 0);
                        }
                        self.dump_append();
                        return Some(code);
                    }
                    Kind::QQ(code) => return Some(*code),
                    Kind::R(name, app) => {
                        if *app {
                            self.append.push(Ap::File(pc));
                        } else {
                            let name = name.clone();
                            self.print_file(&name);
                        }
                    }
                    Kind::TT(j) => {
                        if !self.replaced {
                            pc = *j;
                            continue;
                        } else {
                            self.replaced = false;
                        }
                    }
                    Kind::W(f) => {
                        let f = *f;
                        self.output_ps(None, f + 1);
                    }
                    Kind::WW(f) => {
                        let f = *f;
                        let i = memchr(self.cfg.delim, self.line.act());
                        self.output_ps(i, f + 1);
                    }
                    Kind::X => {
                        self.occ.changed();
                        std::mem::swap(&mut self.line, &mut self.hold)
                    }
                    Kind::Y(t) => {
                        self.occ.changed();
                        let off = self.line.off;
                        for b in self.line.buf[off..].iter_mut() {
                            *b = t[*b as usize];
                        }
                    }
                    Kind::Z => {
                        self.occ.changed();
                        self.line.clear()
                    }
                    Kind::Eq => {
                        self.missing_newline(0);
                        let mut s = self.input.line_number.to_string().into_bytes();
                        s.push(self.cfg.delim);
                        self.streams[0].put(&s);
                        self.after_write(0);
                    }
                    Kind::F => {
                        self.missing_newline(0);
                        let mut s = self.input.name.clone().into_bytes();
                        s.push(self.cfg.delim);
                        self.streams[0].put(&s);
                        self.after_write(0);
                    }
                }
            }
            pc = h.next as usize;
        }
        #[cfg(feature = "prof")]
        let t_end = if unsafe { CMD_ON } {
            let t = Regex::prof_ticks();
            cmd_close(t);
            t
        } else {
            0
        };
        if !self.cfg.quiet {
            self.output_ps(None, 0);
        }
        #[cfg(feature = "prof")]
        if unsafe { CMD_ON } {
            unsafe { CMD_OUTSIDE[1] += Regex::prof_ticks() - t_end };
        }
        None
    }

    pub fn run(&mut self) -> i32 {
        let mut status = 0;
        #[cfg(feature = "icnt")]
        crate::icnt::start();
        #[cfg(feature = "prof")]
        unsafe {
            CMD_ON = std::env::var_os("SEDES_CMDS").is_some();
            if CMD_ON {
                *std::ptr::addr_of_mut!(CMD_PROF) = vec![[0; 8]; self.sc.cmds.len() + 1];
            }
        }
        loop {
            #[cfg(feature = "prof")]
            let t_read = if unsafe { CMD_ON } { Regex::prof_ticks() } else { 0 };
            if !self.read_pattern_space(false) {
                break;
            }
            #[cfg(feature = "prof")]
            unsafe {
                PROF_CYCLES += 1;
                if CMD_ON {
                    CMD_OUTSIDE[0] += Regex::prof_ticks() - t_read;
                }
            }
            let r = self.execute_program();
            #[cfg(feature = "icnt")]
            crate::icnt::close();
            // (a command that ended the cycle: its time ends here)
            #[cfg(feature = "prof")]
            if unsafe { CMD_ON } {
                cmd_close(Regex::prof_ticks());
            }
            if let Some(s) = r {
                status = s;
                break;
            }
        }
        self.input.closedown();
        self.flush_all();
        #[cfg(feature = "icnt")]
        crate::icnt::report();
        #[cfg(feature = "icnt")]
        crate::icnt::report_subs();
        #[cfg(feature = "icnt")]
        crate::icnt::report_engines(&self.sc.engine_texts());
        if self.input.bad_count > 0 {
            status = 2;
        }
        status
    }
}

/// profile: calls that failed, by the length of the run of failures they were in; bytes offered
#[cfg(feature = "prof")]
pub static mut PROF_RUNS: [u64; 64] = [0; 64];
#[cfg(feature = "prof")]
static mut PROF_RUN: u64 = 0;
#[cfg(feature = "prof")]
pub static mut PROF_LEN: u64 = 0;
#[cfg(feature = "prof")]
pub static mut PROF_CYCLES: u64 = 0;
#[cfg(feature = "prof")]
pub static mut PROF_CMDS: u64 = 0;
#[cfg(feature = "prof")]
static mut PROF_LIMIT: Option<(std::time::Instant, f64)> = None;
#[cfg(feature = "prof")]
static mut PROF_DOUBLE: u8 = 0;
#[cfg(feature = "prof")]
pub static mut PROF_KIND: [u64; 6] = [0; 6];

/// profile, per command (`SEDES_CMDS` set): for every command, in ticks,
/// [0] times its address was asked, [1] times it ran, [2] the chain of
/// `runs` that starts at it, [3] its address (regexes included), [4] the
/// command, [5] of that, the regex searches it made (`match_regex`), [6] of
/// that, the loop of `s///g` (`subst_fused`, searches and replacements),
/// [7] the regex calls of [5]
#[cfg(feature = "prof")]
pub static mut CMD_PROF: Vec<[u64; 8]> = Vec::new();
#[cfg(feature = "prof")]
pub static mut CMD_ON: bool = false;
/// the ticks, calls and fused ticks of regex searches so far (read at the
/// start and end of a command), and the command still open: its index and
/// the ticks, searches and fused ticks when it began
#[cfg(feature = "prof")]
pub static mut CMD_SEARCH: (u64, u64, u64) = (0, 0, 0);
#[cfg(feature = "prof")]
static mut CMD_OPEN: (usize, u64, (u64, u64, u64)) = (usize::MAX, 0, (0, 0, 0));
/// the ticks of the cycle outside commands: reading a line, the output at the end of a cycle
#[cfg(feature = "prof")]
pub static mut CMD_OUTSIDE: [u64; 2] = [0; 2];
#[cfg(feature = "prof")]
#[inline(always)]
fn cmd_prof(pc: usize) -> &'static mut [u64; 8] {
    unsafe { &mut (&mut *std::ptr::addr_of_mut!(CMD_PROF))[pc] }
}
#[cfg(feature = "prof")]
#[inline(always)]
fn cmd_close(now: u64) {
    unsafe {
        let (pc, t, s0) = CMD_OPEN;
        if pc != usize::MAX {
            let s = CMD_SEARCH;
            let p = &mut cmd_prof(pc);
            p[1] += 1;
            p[4] += now - t;
            p[5] += s.0 - s0.0;
            p[7] += s.1 - s0.1;
            p[6] += s.2 - s0.2;
            CMD_OPEN.0 = usize::MAX;
        }
    }
}
#[cfg(feature = "prof")]
#[inline(always)]
fn cmd_open(pc: usize, now: u64) {
    unsafe {
        CMD_OPEN = (pc, now, CMD_SEARCH);
    }
}

/// profile: puts the phase of before back when it goes
#[cfg(feature = "prof")]
pub struct Phase(pub usize);
#[cfg(feature = "prof")]
impl Drop for Phase {
    fn drop(&mut self) {
        crate::count::phase(self.0);
    }
}
