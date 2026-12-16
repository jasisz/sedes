//! A regex that is one sequence: bytes, sets of bytes and repetitions of a
//! set, one after the other (with groups around runs of them, `^` in front
//! and `$` behind), nothing else.  Such a regex needs no automaton: a match
//! from a given place is read off the buffer left to right, every
//! repetition taking all it can.
//!
//! Two kinds, told apart when the sequence is made.
//!
//! *Decided* (`det`): no repetition can take a byte that what follows it
//! could begin with (the next element is one byte or set that shares
//! nothing with the repetition's set, or the regex ends there).  Then a
//! repetition in a match takes exactly its run, a match from a place is
//! the only one that ends where it ends or beyond, and an attempt that
//! fails says that no match begins there.  The leftmost place whose
//! attempt succeeds is gnulib's match, and the groups are where the
//! elements meet.
//!
//! *Greedy* (not `det`, and the regex ends in `$`): a repetition may be
//! followed by a byte of its own set, or by another repetition.  It takes
//! its run and gives back to the last place where the next element
//! stands; a repetition after a repetition begins where that one ends.
//! That is the first path in gnulib's order of priority, and when it
//! comes to the end of the buffer it is the match (the span is given:
//! from the place to the end).  When it fails somewhere later, another
//! path might not: the answer is "not known", and the automaton is asked.
//!
//! Nothing here knows of a caller: `s///g` goes through the matches of a
//! decided sequence in one loop (`exec.rs`), an anchored sequence is
//! tried before the automaton (`Regex::exec`).

use super::parse::{self, Assert, Ast, Set};
use super::Regs;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    /// this byte
    Byte(u8),
    /// a byte of the set
    Class(u8),
    /// `c*`
    RunByte(u8),
    /// `[^c]*`: to the next `c`, or the end
    RunNot(u8),
    /// `[^ab]*`, `[^abc]*`
    RunNot2(u8, u8),
    RunNot3(u8, u8, u8),
    /// `S*`
    RunClass(u8),
    /// `.*` where `.` is any byte: to the end
    RunAll,
    /// `[^c]*c` (a run and the byte that ends it, no group between them)
    Past(u8),
    /// after a run that began at `rs`: back by this many bytes, which the
    /// elements that follow read again (`[^;]*[ab];`: the run stops at the
    /// first `;`, and the set stands right before it or nowhere)
    Give(u8),
    /// after a run that began at `rs`: back to the last place in it (or
    /// right after it) where this byte, or a byte of this set, stands
    TrimByte(u8),
    TrimClass(u8),
    Open(u8),
    Close(u8),
    /// the end of the buffer
    End,
}

pub struct Seq {
    /// The elements: `all[..plain]` without the groups, `all[plain..]`
    /// with them (nothing there: the regex has none).  One allocation.
    all: Box<[Op]>,
    plain: u8,
    sets: Box<[Set]>,
    pub nsub: u16,
    /// `^` in front: a match begins at 0 or nowhere
    pub anchored: bool,
    /// `$` behind
    pub ended: bool,
    pub det: bool,
    /// the byte every match begins with (not anchored: the first element is `Byte`)
    pub first: u8,
    /// the bytes that can stand right after `first` in a match, when the
    /// second element is one byte or a set of two or three (how many, 0:
    /// not known so; the bytes)
    pub second: (u8, [u8; 3]),
    /// in the list without groups and in the one with them: the element
    /// that, when the first repetition has come to the end of the buffer,
    /// fails there for want of a byte (255: none)
    never_at: [u8; 2],
    /// calls to let by before it is tried again, and how many after the
    /// next time it has to give up (doubled every time, set to nothing by
    /// a call it answers)
    pub wait: u32,
    pub backoff: u32,
    /// (not anchored, after `exec_from` gave up) no match begins before this place
    pub resume: usize,
    /// (not anchored) the bytes read at places that were no match, less
    /// the bytes passed, of the searches so far (`settle`)
    owed: i64,
    /// the epoch of the buffer (`Occ`) in which the anchored sequence last
    /// said "no match" to a buffer that only grows
    pub missed: u64,
}

/// How an attempt ended.
pub enum Tried {
    /// a match, to here
    End(usize),
    /// no match begins at the place; the bytes from it that were read to know
    No(usize),
    /// no match begins at the place or at any place after it
    Never,
    /// not known (a greedy sequence only)
    Unknown,
}

fn one(s: &Set) -> Option<u8> {
    parse::one_byte(s)
}

fn count(s: &Set) -> u32 {
    s.iter().map(|w| w.count_ones()).sum()
}

fn meets(a: &Set, b: &Set) -> bool {
    (0..4).any(|i| a[i] & b[i] != 0)
}

fn byte_set(c: u8) -> Set {
    let mut s = [0u64; 4];
    parse::set_add(&mut s, c);
    s
}

/// an element of the sequence as it is read off the tree
enum El {
    One(Set),
    Run(Set),
    Open(usize),
    Close(usize),
    Bol,
    Eol,
}

fn flat(t: &Ast, out: &mut Vec<El>) -> bool {
    match t {
        Ast::Empty => true,
        Ast::Set(s) => {
            out.push(El::One(*s));
            true
        }
        Ast::Lit(v) => {
            out.extend(v.iter().map(|&c| El::One(byte_set(c))));
            true
        }
        Ast::Cat(a, b) => flat(a, out) && flat(b, out),
        Ast::Star(a) => match &**a {
            Ast::Set(s) => {
                out.push(El::Run(*s));
                true
            }
            _ => false,
        },
        Ast::Group(g, a, opt) => {
            if *opt {
                return false;
            }
            out.push(El::Open(*g));
            let r = flat(a, out);
            out.push(El::Close(*g));
            r
        }
        Ast::Assert(Assert::Bol | Assert::BufFirst) => {
            out.push(El::Bol);
            true
        }
        Ast::Assert(Assert::Eol | Assert::BufLast) => {
            out.push(El::Eol);
            true
        }
        _ => false,
    }
}

impl Seq {
    /// The sequence of the regex `t`, if it is one.  `multiline`: the M
    /// flag (`^` and `$` then stand at every newline: not taken).
    pub fn new(t: &Ast, nsub: usize, multiline: bool) -> Option<Seq> {
        let mut els = Vec::new();
        if nsub > 100 || !flat(t, &mut els) {
            return None;
        }
        // `^` only in front (groups may open before it), `$` only behind
        let n = els.len();
        let mut anchored = false;
        let mut ended = false;
        let mut seen = false;
        for (i, e) in els.iter().enumerate() {
            match e {
                El::Bol => {
                    if seen || anchored || multiline {
                        return None;
                    }
                    anchored = true;
                }
                El::Eol => {
                    if multiline || els[i + 1..].iter().any(|x| !matches!(x, El::Close(_))) {
                        return None;
                    }
                    if ended {
                        return None;
                    }
                    ended = true;
                }
                El::One(_) | El::Run(_) => seen = true,
                _ => {}
            }
        }
        let _ = n;
        // (a group copied by an interval stands twice: not a sequence)
        let mut opened = [false; 101];
        for e in &els {
            if let El::Open(g) = e {
                if *g >= nsub || opened[*g] {
                    return None;
                }
                opened[*g] = true;
            }
        }
        // what stands after a place, groups aside
        let next = |i: usize| els[i + 1..].iter().find(|x| !matches!(x, El::Open(_) | El::Close(_)));
        let mut sets: Vec<Set> = Vec::new();
        let mut set_of = |s: &Set| -> Option<u8> {
            if let Some(i) = sets.iter().position(|x| x == s) {
                return Some(i as u8);
            }
            if sets.len() == 255 {
                return None;
            }
            sets.push(*s);
            Some(sets.len() as u8 - 1)
        };
        let mut det = true;
        let mut cops: Vec<Op> = Vec::new();
        for (i, e) in els.iter().enumerate() {
            match e {
                El::Bol => {}
                El::Eol => cops.push(Op::End),
                El::Open(g) => cops.push(Op::Open(*g as u8)),
                El::Close(g) => cops.push(Op::Close(*g as u8)),
                El::One(s) => match one(s) {
                    Some(c) => cops.push(Op::Byte(c)),
                    None => {
                        if count(s) == 0 {
                            return None;
                        }
                        cops.push(Op::Class(set_of(s)?))
                    }
                },
                El::Run(s) => {
                    let k = count(s);
                    if k == 0 {
                        return None;
                    }
                    let not: Vec<u8> = if k >= 253 { (0..=255u8).filter(|&b| !parse::set_has(s, b)).collect() } else { Vec::new() };
                    cops.push(if k == 256 {
                        Op::RunAll
                    } else if k == 255 {
                        Op::RunNot(not[0])
                    } else if k == 254 {
                        Op::RunNot2(not[0], not[1])
                    } else if k == 253 {
                        Op::RunNot3(not[0], not[1], not[2])
                    } else if let Some(c) = one(s) {
                        Op::RunByte(c)
                    } else {
                        Op::RunClass(set_of(s)?)
                    });
                    // The elements after the run are bytes of its own set and
                    // then one that is not (or the end): the run stops at the
                    // first byte not its own, which is the last one's place,
                    // and gives back exactly the bytes before it.  So one
                    // match from a place still, or none.
                    let give = {
                        let mut k = 0;
                        while let Some(El::One(t)) = els.get(i + 1 + k) {
                            if (0..4).any(|w| t[w] & !s[w] != 0) {
                                break;
                            }
                            k += 1;
                        }
                        let ends = match els.get(i + 1 + k) {
                            Some(El::One(u)) => !meets(s, u),
                            Some(El::Eol) => true,
                            _ => false,
                        };
                        if k > 0 && k <= GIVE_MOST && ends && count(s) < 256 {
                            k
                        } else {
                            0
                        }
                    };
                    if give > 0 {
                        cops.push(Op::Give(give as u8));
                        continue;
                    }
                    match next(i) {
                        None | Some(El::Eol) => {}
                        Some(El::One(t)) => {
                            if meets(s, t) {
                                det = false;
                                cops.push(match one(t) {
                                    Some(c) => Op::TrimByte(c),
                                    None => Op::TrimClass(set_of(t)?),
                                });
                            }
                        }
                        Some(El::Run(_)) => det = false,
                        Some(_) => return None,
                    }
                }
            }
        }
        if !det && !ended {
            return None;
        }
        let mut ops: Vec<Op> = Vec::new();
        for (i, o) in cops.iter().enumerate() {
            match *o {
                Op::Open(_) | Op::Close(_) => {}
                Op::Byte(c) if matches!(ops.last(), Some(Op::RunNot(d)) if *d == c) && i > 0 && matches!(cops[i - 1], Op::RunNot(_)) => {
                    *ops.last_mut().unwrap() = Op::Past(c);
                }
                o => ops.push(o),
            }
        }
        if ops.len() > 250 || cops.len() > 250 {
            return None;
        }
        let first = match ops.first() {
            Some(Op::Byte(c)) => *c,
            _ => {
                if !anchored {
                    // (a sequence that is not anchored is looked for by its first byte)
                    return None;
                }
                0
            }
        };
        let second = match ops.get(1) {
            Some(Op::Byte(c)) => (1, [*c; 3]),
            Some(Op::Class(k)) => {
                let m: Vec<u8> = (0..=255u8).filter(|&b| parse::set_has(&sets[*k as usize], b)).collect();
                if m.len() <= 3 {
                    (m.len() as u8, [m[0], m[m.len() - 1], m[m.len() / 2]])
                } else {
                    (0, [0; 3])
                }
            }
            _ => (0, [0; 3]),
        };
        let is_run = |o: &Op| matches!(o, Op::RunByte(_) | Op::RunNot(_) | Op::RunNot2(..) | Op::RunNot3(..) | Op::RunClass(_) | Op::RunAll | Op::Past(_));
        let never = |l: &[Op]| -> u8 {
            let fr = match l.iter().position(is_run) {
                Some(x) => x,
                None => return 255,
            };
            if let Op::Past(_) = l[fr] {
                return fr as u8;
            }
            match l[fr + 1..].iter().position(|o| !matches!(o, Op::Open(_) | Op::Close(_))) {
                Some(x) if matches!(l[fr + 1 + x], Op::Byte(_) | Op::Class(_)) => (fr + 1 + x) as u8,
                _ => 255,
            }
        };
        let never_at = [never(&ops), if det { never(&cops) } else { 255 }];
        let plain = ops.len() as u8;
        if cops.len() != ops.len() {
            ops.extend_from_slice(&cops);
        }
        Some(Seq { all: ops.into(), plain, sets: sets.into(), nsub: nsub as u16, anchored, ended, det, first, second, never_at, wait: 0, backoff: 0, owed: 0, resume: 0, missed: u64::MAX })
    }

    /// The elements without the groups (0) or with them (1).
    #[inline(always)]
    fn list(&self, l: usize) -> &[Op] {
        let k = self.plain as usize;
        // SAFETY: plain <= all.len()
        unsafe {
            if l == 1 { self.all.get_unchecked(k..) } else { self.all.get_unchecked(..k) }
        }
    }
    #[inline(always)]
    pub fn has_groups(&self) -> bool {
        self.all.len() > self.plain as usize
    }

    #[inline(always)]
    fn has(&self, k: u8, b: u8) -> bool {
        // SAFETY: `k` was given out by `set_of`
        let s = unsafe { self.sets.get_unchecked(k as usize) };
        s[(b >> 6) as usize] >> (b & 63) & 1 != 0
    }

    /// One element at `p`: true if it stands (and `p` is past it).  `rs`:
    /// where the last repetition began.
    #[inline(always)]
    fn step<const CAPS: bool>(&self, op: Op, buf: &[u8], p: &mut usize, rs: &mut usize, regs: &mut [(isize, isize)]) -> bool {
        let len = buf.len();
        match op {
            Op::Byte(c) => {
                if *p < len && buf[*p] == c {
                    *p += 1;
                } else {
                    return false;
                }
            }
            Op::Class(k) => {
                if *p < len && self.has(k, buf[*p]) {
                    *p += 1;
                } else {
                    return false;
                }
            }
            Op::Past(c) => match find_byte(buf, *p, c) {
                Some(q) => {
                    *rs = *p;
                    *p = q + 1;
                }
                None => {
                    *p = len;
                    return false;
                }
            },
            Op::RunNot(c) => {
                *rs = *p;
                *p = find_byte(buf, *p, c).unwrap_or(len);
            }
            Op::RunNot2(a, b) => {
                *rs = *p;
                *p = if *p < len { super::find::at::<2>([a, b, 0], buf, *p).map_or(len, |x| *p + x) } else { len };
            }
            Op::RunNot3(a, b, c) => {
                *rs = *p;
                *p = if *p < len { super::find::at::<3>([a, b, c], buf, *p).map_or(len, |x| *p + x) } else { len };
            }
            Op::RunByte(c) => {
                *rs = *p;
                let mut q = *p;
                while q < len && buf[q] == c {
                    q += 1;
                }
                *p = q;
            }
            Op::RunClass(k) => {
                *rs = *p;
                let mut q = *p;
                while q < len && self.has(k, buf[q]) {
                    q += 1;
                }
                *p = q;
            }
            Op::RunAll => {
                *rs = *p;
                *p = len;
            }
            Op::Open(g) => {
                if CAPS {
                    regs[g as usize + 1].0 = *p as isize;
                }
            }
            Op::Close(g) => {
                if CAPS {
                    regs[g as usize + 1].1 = *p as isize;
                }
            }
            Op::Give(k) => {
                if *p - *rs < k as usize {
                    return false;
                }
                *p -= k as usize;
            }
            Op::End => return *p == len,
            // (not in a decided sequence; `attempt_greedy` has its own)
            Op::TrimByte(_) | Op::TrimClass(_) => return false,
        }
        true
    }

    /// One attempt of a decided sequence: the match that begins at `at`,
    /// read with the first `skip` elements taken as standing (the caller
    /// has compared them).  `CAPS`: with the groups, into `regs[1..]`.
    #[inline(always)]
    pub fn attempt<const CAPS: bool>(&self, buf: &[u8], at: usize, skip: usize, regs: &mut [(isize, isize)]) -> Tried {
        debug_assert!(self.det);
        let l = (CAPS && self.has_groups()) as usize;
        let ops = self.list(l);
        let mut p = at + skip;
        let mut rs = p;
        let mut i = skip;
        while i < ops.len() {
            // SAFETY: i < ops.len()
            let op = *unsafe { ops.get_unchecked(i) };
            if !self.step::<CAPS>(op, buf, &mut p, &mut rs, regs) {
                return self.failed(l, i, p, at, buf.len());
            }
            i += 1;
        }
        Tried::End(p)
    }

    /// One attempt of a greedy sequence from `at`.  A repetition that what
    /// follows it could have begun in gives back to the last place where
    /// that stands; when the attempt fails later, to the place before, and
    /// so on from the last such repetition back to the first: the order of
    /// gnulib's paths.  The first that comes to the end is the match.
    /// After `SEQ_FUEL` such returns, or where a repetition that follows
    /// another would have to give way, the answer is "not known".
    #[inline(never)]
    pub fn attempt_greedy<const CAPS: bool>(&self, buf: &[u8], at: usize, regs: &mut [(isize, isize)]) -> Tried {
        let ops = self.list((CAPS && self.has_groups()) as usize);
        let len = buf.len();
        let mut p = at;
        let mut rs = p;
        let mut i = 0;
        // the repetitions that have given back: the element, where the run began, where it ends now
        let mut stack = [(0u8, 0usize, 0usize); SEQ_DEPTH];
        let mut sp = 0;
        let mut fuel = SEQ_FUEL;
        loop {
            while i < ops.len() {
                let op = ops[i];
                let ok = match op {
                    Op::TrimByte(_) | Op::TrimClass(_) => {
                        // (right after the run: a byte of the next set that is not the run's)
                        let stay = match op {
                            Op::TrimClass(k) => p < len && self.has(k, buf[p]),
                            _ => false,
                        };
                        if stay {
                            if sp == SEQ_DEPTH {
                                return Tried::Unknown;
                            }
                            stack[sp] = (i as u8, rs, p);
                            sp += 1;
                            true
                        } else {
                            match self.before(op, buf, rs, p) {
                                Some(q) => {
                                    if sp == SEQ_DEPTH {
                                        return Tried::Unknown;
                                    }
                                    stack[sp] = (i as u8, rs, q);
                                    sp += 1;
                                    p = q;
                                    true
                                }
                                None => false,
                            }
                        }
                    }
                    _ => self.step::<CAPS>(op, buf, &mut p, &mut rs, regs),
                };
                if ok {
                    i += 1;
                    continue;
                }
                // back to the last repetition that can end earlier
                loop {
                    if sp == 0 || fuel == 0 {
                        return Tried::Unknown;
                    }
                    fuel -= 1;
                    sp -= 1;
                    let (ti, trs, tq) = stack[sp];
                    if let Some(q) = self.before(ops[ti as usize], buf, trs, tq) {
                        stack[sp] = (ti, trs, q);
                        sp += 1;
                        p = q;
                        i = ti as usize + 1;
                        break;
                    }
                }
            }
            return Tried::End(p);
        }
    }

    /// The last place in `rs..q` where the byte or the set of the element
    /// `op` (a `Trim`) stands.
    #[inline(always)]
    fn before(&self, op: Op, buf: &[u8], rs: usize, q: usize) -> Option<usize> {
        match op {
            Op::TrimByte(c) => memchr::memrchr(c, &buf[rs..q]).map(|x| rs + x),
            Op::TrimClass(k) => {
                let mut q = q;
                while q > rs {
                    q -= 1;
                    if self.has(k, buf[q]) {
                        return Some(q);
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// What an attempt that could not go on at the element `i` (of the
    /// list `l`: 1 with groups) says, standing at `p`.
    #[inline(always)]
    fn failed(&self, l: usize, i: usize, p: usize, at: usize, len: usize) -> Tried {
        // The first repetition came to the end of the buffer and what
        // follows it needs a byte: the repetition of every later attempt
        // begins further on, in bytes that are all its own, comes to the
        // end too, and fails the same.
        if p == len && i == self.never_at[l] as usize {
            return Tried::Never;
        }
        Tried::No(p - at)
    }

    /// The anchored sequence on `buf` from 0.  Some(true): a match (`regs`
    /// as the mode asks); Some(false): none; None: not known.
    #[inline(always)]
    pub fn exec_anchored(&mut self, buf: &[u8], caps: u8, regs: &mut Regs) -> Option<bool> {
        match caps {
            0 => self.exec_anchored_as::<0>(buf, regs),
            1 => self.exec_anchored_as::<1>(buf, regs),
            _ => self.exec_anchored_as::<2>(buf, regs),
        }
    }
    /// (one function a mode: the call that only asks yes or no, the
    /// commonest, saves no more registers than its own attempt needs)
    #[inline(never)]
    fn exec_anchored_as<const CAPS: u8>(&mut self, buf: &[u8], regs: &mut Regs) -> Option<bool> {
        let caps = CAPS;
        debug_assert!(self.anchored);
        let r = if caps == 2 {
            regs.clear();
            regs.resize(self.nsub as usize + 1, (-1, -1));
            if self.det {
                self.attempt::<true>(buf, 0, 0, regs)
            } else {
                self.attempt_greedy::<true>(buf, 0, regs)
            }
        } else if self.det {
            self.attempt::<false>(buf, 0, 0, regs)
        } else {
            self.attempt_greedy::<false>(buf, 0, regs)
        };
        match r {
            Tried::End(e) => {
                if caps == 1 {
                    regs.clear();
                    regs.push((0, e as isize));
                } else if caps == 2 {
                    regs[0] = (0, e as isize);
                }
                self.backoff = 0;
                Some(true)
            }
            Tried::No(_) | Tried::Never => {
                self.backoff = 0;
                Some(false)
            }
            Tried::Unknown => {
                self.gave_up();
                None
            }
        }
    }

    /// A sequence that is not anchored, from `from` on: the places its
    /// first byte stands at, one after the other.  A greedy one is tried
    /// at the first place only (a match there is the leftmost; "no" there
    /// is not known).  As `exec_anchored` otherwise.
    #[inline(never)]
    pub fn exec_from(&mut self, buf: &[u8], from: usize, caps: u8, regs: &mut Regs, occ: &mut super::Occ) -> Option<bool> {
        debug_assert!(!self.anchored);
        if caps == 2 {
            regs.clear();
            regs.resize(self.nsub as usize + 1, (-1, -1));
        }
        let mut look = from;
        let mut debt = self.owed();
        let mut last;
        let r = loop {
            // (where the byte stands is known to `occ` from other searches of this buffer, and kept for them)
            let cand = match occ.next(self.first, buf, look) {
                Some(c) => c,
                None => {
                    last = buf.len();
                    break Some(false);
                }
            };
            last = cand;
            let t = match (self.det, caps == 2) {
                (true, true) => self.attempt::<true>(buf, cand, 0, regs),
                (true, false) => self.attempt::<false>(buf, cand, 1, regs),
                (false, true) => self.attempt_greedy::<true>(buf, cand, regs),
                (false, false) => self.attempt_greedy::<false>(buf, cand, regs),
            };
            match t {
                Tried::End(e) => {
                    if caps == 1 {
                        regs.clear();
                        regs.push((cand as isize, e as isize));
                    } else if caps == 2 {
                        regs[0] = (cand as isize, e as isize);
                    }
                    last = e;
                    break Some(true);
                }
                Tried::Never => {
                    last = buf.len();
                    break Some(false);
                }
                Tried::No(i) => {
                    debt += (i + super::SEQ_CAND) as isize;
                    look = cand + 1;
                    if debt * super::SEQ_DEBT.1 as isize > ((cand - from) * super::SEQ_DEBT.0 + super::SEQ_SLACK) as isize {
                        self.resume = look;
                        break None;
                    }
                }
                Tried::Unknown => {
                    self.resume = cand;
                    break None;
                }
            }
        };
        if self.det {
            self.settle(debt, last - from, r.is_none());
        } else {
            match r {
                Some(_) => self.backoff = 0,
                None => self.gave_up(),
            }
        }
        r
    }

    pub fn gave_up(&mut self) {
        self.backoff = self.backoff.saturating_mul(2).saturating_add(1);
        self.wait = self.backoff;
    }

    /// What the searches so far have read in vain, less what they passed
    /// (`settle`): a search begins with it as its debt.  Below zero: they
    /// have passed more.
    #[inline(always)]
    pub fn owed(&self) -> isize {
        self.owed as isize
    }

    /// The end of a search that is not anchored: it had `debt` (with what
    /// it began with) and passed `passed` bytes; `gave_up`: the debt came
    /// to more than the bytes passed and `SEQ_SLACK`.  The balance is kept
    /// for the next search, so the rule is one over all the searches of
    /// the regex, however short the buffers: what was read in vain is
    /// never more than what was passed and the slack, and a regex that is
    /// over stays over (each further try, after a wait that doubles, ends
    /// at its first place that is no match) until matches pay it back.
    #[inline(always)]
    pub fn settle(&mut self, debt: isize, passed: usize, gave_up: bool) {
        // (kept whole, on either side: a regex whose buffers change for
        // the worse reads in vain as much as it has passed before, no
        // more.  A credit cut at 0 or at 1024, or one that fades by a
        // sixteenth a search, loses that sooner and costs 0.6 to 0.8 %
        // where short buffers of both kinds come mixed: DESIGN.md 18)
        self.owed = (debt - (passed * super::SEQ_DEBT.0 / super::SEQ_DEBT.1) as isize) as i64;
        if gave_up {
            self.gave_up();
        } else {
            self.backoff >>= 1;
        }
    }
}

/// The first `c` in `buf` at or after `p`.  The first bytes are read here,
/// eight at a time: most of what is looked for stands within a few bytes,
/// and a call costs more than they do.  Then memchr: `find::at` here
/// is 2 % fewer cycles on `Nat.two_pow` but makes the mark loop (`-z`,
/// 3.2 MB) run 20 % slower in most runs (DESIGN section 23).
#[inline(always)]
pub fn find_byte(buf: &[u8], mut p: usize, c: u8) -> Option<usize> {
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    let len = buf.len();
    let pat = LO * c as u64;
    let mut k = 0;
    while k < NEAR && p + 8 <= len {
        // SAFETY: p + 8 <= len
        let w = unsafe { std::ptr::read_unaligned(buf.as_ptr().add(p) as *const u64) }.to_le() ^ pat;
        let z = w.wrapping_sub(LO) & !w & HI;
        if z != 0 {
            return Some(p + (z.trailing_zeros() >> 3) as usize);
        }
        p += 8;
        k += 1;
    }
    memchr::memchr(c, &buf[p..]).map(|x| p + x)
}

impl Seq {
    /// The next place at or after `p` where a match can begin: its first
    /// byte, and the second where that is known (`find::pair`).
    #[inline(always)]
    pub fn next_place(&self, buf: &[u8], p: usize) -> Option<usize> {
        if self.second.0 == 1 {
            super::find::pair::<1>(self.first, self.second.1, buf, p)
        } else {
            find_byte(buf, p, self.first)
        }
    }
}

/// The most bytes a run gives back to the elements after it (`Op::Give`).
const GIVE_MOST: usize = 8;

/// How many times a greedy attempt goes back to a repetition before it
/// says "not known", and how many repetitions it keeps open at once.
pub const SEQ_FUEL: u32 = 32;
const SEQ_DEPTH: usize = 8;
/// The words `find_byte` reads before it calls `memchr`.
pub const NEAR: usize = 2;
