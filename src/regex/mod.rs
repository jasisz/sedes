//! The regex engine of sedes.  The specification is what gnulib's regexec
//! computes for GNU sed 4.10 in the C locale: leftmost start, longest end,
//! groups from the first path in priority order over exactly that span.

pub mod dfa;
pub mod find;
pub mod nfa;
pub mod parse;
pub mod seq;

use dfa::{Back, Fwd, Skip, STRETCH, BORN, FLAGS, M, M_FRESH, M_LOST, NEXT, SHIFT, SPECIAL, UNK};
use nfa::*;
use nfa::starts_at_zero;
use std::collections::{HashMap, HashSet};

pub type Regs = Vec<(isize, isize)>;
const PRE_N: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// is there a match
    Bool,
    /// regs[0]
    Span,
    /// all groups
    Caps,
}

/// In which modes a sequence is tried before the automaton: bits 0 to 2
/// an anchored one or one that ends in `$`, by `Mode`; bits 4 to 6 one
/// with a literal start
/// (SEDES_SEQ in the environment of a debug or measuring run says
/// otherwise).
const SEQ_MODES: u8 = 0xf7;
/// (in `Regex::seq_modes`: the sequence of bits 0 to 2 is anchored)
const SEQ_ANCHORED: u8 = 8;
fn seq_modes() -> u8 {
    static M: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *M.get_or_init(|| std::env::var("SEDES_SEQ").ok().and_then(|v| v.parse::<u8>().ok()).map_or(SEQ_MODES, |v| v & 0xf7))
}
/// (the same for the loop of `s///g`: bit 3)
pub fn seq_fuse() -> bool {
    static M: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *M.get_or_init(|| std::env::var("SEDES_SEQ").ok().and_then(|v| v.parse::<u8>().ok()).map_or(true, |v| v & 8 != 0))
}
/// A sequence that is not anchored gives up when the bytes it has read at
/// places that were no match (past the literal start, which the search
/// for the place compared) are more than this many for a byte of the
/// buffer passed (as a fraction), and this many besides.
pub const SEQ_DEBT: (usize, usize) = (1, 1);
pub const SEQ_SLACK: usize = 64;
/// What it costs to go to the next place and begin there, in bytes read:
/// added for every place that was no match.  (Places that begin like a
/// match every few bytes are cheaper to the automaton, which does not
/// begin anew.)
pub const SEQ_CAND: usize = 2;

#[cfg(feature = "icnt")]
macro_rules! icr {
    ($c:expr, $e:expr) => {{
        if unsafe { crate::icnt::ON } {
            let a = crate::icnt::mark();
            let r = $e;
            crate::icnt::sub($c, a, crate::icnt::mark());
            r
        } else {
            $e
        }
    }};
}
#[cfg(not(feature = "icnt"))]
macro_rules! icr {
    ($c:expr, $e:expr) => {
        $e
    };
}
/// A regex as the script holds it: the automata are built at the first use,
/// and never for a regex that is plain text (`alit`).
#[repr(C)]
pub struct Regex {
    /// The first bytes of every match (up to `PRE_N` of them; none: 0),
    /// known once the automata are built (a regex that is plain text has
    /// them from its tree, `alit` 3, and no automata): where they do not
    /// stand in the buffer the answer is no, and nothing of the automata is
    /// read.
    pre_len: u8,
    pre: [u8; PRE_N],
    /// `pre` is the whole literal start the automaton looks for
    pre_whole: bool,
    /// the regex is `pre` and nothing else: where it stands is the match
    all_lit: bool,
    /// there is an `inner`; and the calls to let by before it is asked again
    has_inner: bool,
    in_wait: u32,
    /// `pre` stands nowhere from `np_from` up to `np_upto` in the buffer of
    /// the epoch `np_epoch`
    np_from: u32,
    np_epoch: u64,
    np_upto: usize,
    /// the automaton has kept where it stood when it failed in this epoch
    en_epoch: u64,
    /// the tree has an assertion (the unions of `runs` ask at the start)
    asserts: bool,
    /// the regex is an anchored sequence (`seq`), which is tried before
    /// the automaton in the modes of this mask (bit: `Mode`)
    seq_modes: u8,
    /// whether the regex is a sequence has been looked at
    seq_looked: bool,
    multiline: bool,
    icase: bool,
    has_backref: bool,
    /// a union made by `union`: nobody asks for its tree again
    made: bool,
    /// a regex that is plain text, answered by the text without automata:
    /// 0 not looked at yet; 1 `^text` (no M), compared at the start of the
    /// buffer; 3 text of two bytes or more anywhere, looked for by its first
    /// bytes (`pre`) and compared where they stand; 2 neither (or a grown
    /// buffer came: the automata answer from then on).  No groups, no I, no
    /// back-references.  (A script of node pages has tens of thousands of
    /// such addresses: automata for each cost ~2.7 KB that stay to the end.)
    alit: u8,
    alit_text: Option<Box<[u8]>>,
    eng: Option<Box<Engine>>,
    /// the regex as one sequence, if it is one (`seq.rs`); the bytes for
    /// it are those of the four flags above, which stood at the end
    seq: Option<Box<seq::Seq>>,
    /// a text that every match holds past its literal start (`Inner`)
    inner: Option<Box<Inner>>,
    #[cfg(feature = "prof")]
    pub prof: (u64, u64, u64, Vec<u8>),
    #[cfg(feature = "prof")]
    pub prof_bytes: u64,
    pub nsub: usize,
    ast: parse::Ast,
}

impl Regex {
    pub fn new(p: parse::Parsed, multiline: bool, icase: bool) -> Regex {
        Regex {
            #[cfg(feature = "prof")]
            prof: (0, 0, 0, Vec::new()),
            #[cfg(feature = "prof")]
            prof_bytes: 0,
            nsub: p.nsub, asserts: p.shape & (parse::SH_ANCHOR | parse::SH_WORD) != 0, ast: p.ast, multiline, icase, has_backref: p.has_backref, made: false, alit: 0, alit_text: None, eng: None, pre_len: 0, pre: [0; PRE_N], pre_whole: false, all_lit: false, has_inner: false, in_wait: 0, np_from: 0, np_epoch: 0, np_upto: 0, en_epoch: 0, inner: None, seq: None, seq_modes: 0, seq_looked: false }
    }
    #[inline]
    pub fn exec(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        self.exec_as::<false>(buf, from, mode, regs, occ)
    }
    /// The same for an address: yes or no from the start of the buffer,
    /// the commonest call of all.  The search for a literal start and an
    /// anchored sequence are in the caller, without a frame of their own.
    /// `exec` (the searches of `s`) keeps them in frames of their own, as
    /// before: there a bigger frame costs every call more than the frames
    /// it saves (section 21).
    #[inline(always)]
    pub fn exec_addr(&mut self, buf: &[u8], regs: &mut Regs, occ: &mut Occ) -> bool {
        self.exec_as::<true>(buf, 0, Mode::Bool, regs, occ)
    }
    #[inline(always)]
    fn exec_as<const IN: bool>(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        if self.eng.is_none() {
            if self.alit != 2 {
                return self.exec_alit(buf, from, mode, regs, occ);
            }
            self.build();
        }
        if occ.grown {
            return icr!(0, self.exec_grown(buf, from, mode, regs, occ));
        }
        if self.pre_len != 0 {
            return if IN { self.exec_pre::<true>(buf, from, mode, regs, occ) } else { self.exec_pre_out(buf, from, mode, regs, occ) };
        }
        if self.seq_modes >> mode as u8 & 1 != 0 {
            return icr!(1, if IN { self.exec_seq(buf, from, mode, regs, occ) } else { self.exec_seq_out(buf, from, mode, regs, occ) });
        }
        icr!(6, self.exec_eng(buf, from, mode, regs, occ))
    }
    #[inline(never)]
    fn exec_pre_out(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        self.exec_pre::<false>(buf, from, mode, regs, occ)
    }
    #[inline(never)]
    fn exec_seq_out(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        self.exec_seq_slow(buf, from, mode, regs, occ)
    }
    /// Whether the sequence is not to be tried this time (it gave up, and
    /// waits: one time less from now), or is not there (the loop of
    /// `s///g` has it).
    #[inline(always)]
    pub fn seq_waits(&mut self) -> bool {
        match self.seq.as_mut() {
            Some(q) => {
                let w = q.wait > 0;
                q.wait -= w as u32;
                w
            }
            None => true,
        }
    }
    /// The same by the sequence that the regex is, where it has no literal
    /// start to be looked for by (it is anchored, or ends in `$`); the
    /// automaton where the sequence cannot tell.
    #[inline(always)]
    fn exec_seq(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        // (the commonest call, an anchored sequence that does not wait, goes
        // straight to it: no frame of its own in between)
        #[cfg(not(feature = "prof"))]
        if self.seq_modes & SEQ_ANCHORED != 0 {
            if let Some(s) = self.seq.as_mut() {
                if s.wait == 0 {
                    if from > 0 {
                        return false;
                    }
                    if let Some(r) = s.exec_anchored(buf, mode as u8, regs) {
                        #[cfg(debug_assertions)]
                        self.seq_check(buf, from, mode, r, regs, occ);
                        return r;
                    }
                    return self.exec_eng(buf, from, mode, regs, occ);
                }
            }
        }
        self.exec_seq_slow_out(buf, from, mode, regs, occ)
    }
    #[inline(never)]
    fn exec_seq_slow_out(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        self.exec_seq_slow(buf, from, mode, regs, occ)
    }
    /// (debug) the answer of the sequence is the automaton's
    #[cfg(debug_assertions)]
    fn seq_check(&mut self, buf: &[u8], from: usize, mode: Mode, r: bool, regs: &Regs, occ: &mut Occ) {
        let mut r0 = Regs::new();
        let want = self.eng.as_mut().unwrap().exec(buf, from, usize::MAX, mode, &mut r0, occ);
        assert_eq!(want, r, "sequence: another answer");
        if want && mode != Mode::Bool {
            assert_eq!(r0, *regs, "sequence: another match");
        }
    }
    #[inline(always)]
    fn exec_seq_slow(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        // (it gave up, and waits: nothing of it is so much as set up)
        if self.seq_waits() {
            return self.exec_eng(buf, from, mode, regs, occ);
        }
        self.exec_seq_try(buf, from, mode, regs, occ)
    }
    #[inline(never)]
    fn exec_seq_try(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        let anchored = self.seq_modes & SEQ_ANCHORED != 0;
        if anchored && from > 0 {
            return false;
        }
        // (taken out by the loop of `s///g`, whose debug build asks here: the automaton answers)
        let s = match self.seq.as_mut() {
            Some(s) => s,
            None => return self.exec_eng(buf, from, mode, regs, occ),
        };
        {
            #[cfg(feature = "prof")]
            let t = unsafe { ticks() };
            let r = if anchored { s.exec_anchored(buf, mode as u8, regs) } else { s.exec_from(buf, from, mode as u8, regs, occ) };
            #[cfg(feature = "prof")]
            if let Some(r) = r {
                self.prof.0 += 1;
                self.prof.1 += unsafe { ticks() } - t;
                self.prof.2 += r as u64;
                self.prof_bytes += (buf.len() - from) as u64;
            }
            if let Some(r) = r {
                #[cfg(debug_assertions)]
                {
                    let mut r0 = Regs::new();
                    let want = self.eng.as_mut().unwrap().exec(buf, from, usize::MAX, mode, &mut r0, occ);
                    assert_eq!(want, r, "sequence: another answer");
                    if want && mode != Mode::Bool {
                        assert_eq!(r0, *regs, "sequence: another match");
                    }
                }
                return r;
            }
            if !anchored {
                // (no match begins before the place the sequence came to: the automaton goes on from there)
                let at = self.seq.as_ref().unwrap().resume;
                #[cfg(debug_assertions)]
                {
                    let mut r0 = Regs::new();
                    let want = self.eng.as_mut().unwrap().exec(buf, from, usize::MAX, mode, &mut r0, occ);
                    let got = self.exec_eng(buf, at, mode, regs, occ);
                    assert_eq!(want, got, "sequence: going on changed the answer");
                    if want && mode != Mode::Bool {
                        let n = if mode == Mode::Span { 1 } else { r0.len() };
                        assert_eq!(r0[..n], regs[..n], "sequence: going on changed the match");
                    }
                }
                return self.exec_eng(buf, at, mode, regs, occ);
            }
        }
        self.exec_eng(buf, from, mode, regs, occ)
    }
    #[inline(always)]
    fn exec_eng(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        #[cfg(feature = "prof")]
        {
            let t = unsafe { ticks() };
            let r = self.eng.as_mut().unwrap().exec(buf, from, usize::MAX, mode, regs, occ);
            self.prof.0 += 1;
            self.prof.1 += unsafe { ticks() } - t;
            self.prof.2 += r as u64;
            self.prof_bytes += (buf.len() - from) as u64;
            return r;
        }
        #[cfg(not(feature = "prof"))]
        self.eng.as_mut().unwrap().exec(buf, from, usize::MAX, mode, regs, occ)
    }
    /// The same for a regex with a literal start, which is looked for
    /// first.  A miss, the commonest answer, sets up no more than the
    /// search needs.  For an address (`IN`) it and what it calls on a hit
    /// are in the caller; otherwise the hit is `exec_found_out`, a frame of
    /// its own (section 21).
    #[inline(always)]
    fn exec_pre<const IN: bool>(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        let at = icr!(2, self.starts(buf, from, self.pre_len as usize, occ));
        if at == usize::MAX {
            #[cfg(feature = "prof")]
            {
                self.prof.0 += 1;
            }
            return false;
        }
        if IN {
            self.exec_found(buf, from, at, mode, regs, occ)
        } else {
            self.exec_found_out(buf, from, at, mode, regs, occ)
        }
    }
    #[inline(never)]
    fn exec_found_out(&mut self, buf: &[u8], from: usize, at: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        self.exec_found(buf, from, at, mode, regs, occ)
    }
    /// The same for a regex with a literal start, which first stands at
    /// `at`.  A regex that is nothing but that text has its match there:
    /// the leftmost place, and no other length.
    #[inline(always)]
    fn exec_found(&mut self, buf: &[u8], from: usize, at: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        let mut from = from;
        let mut at = at;
        if self.all_lit {
            #[cfg(debug_assertions)]
            {
                let mut r0 = Regs::new();
                let want = self.eng.as_mut().unwrap().exec(buf, from, usize::MAX, mode, &mut r0, occ);
                assert!(want, "a regex that is a text: the text stands, the automaton has no match");
                if mode != Mode::Bool {
                    assert_eq!(&r0[..], &[(at as isize, (at + self.pre_len as usize) as isize)][..], "a regex that is a text: another match");
                }
            }
            #[cfg(feature = "prof")]
            {
                self.prof.0 += 1;
                self.prof.2 += 1;
            }
            if mode != Mode::Bool {
                regs.clear();
                regs.push((at as isize, (at + self.pre_len as usize) as isize));
            }
            return true;
        }
        {
            if self.has_inner {
                if self.in_wait > 0 {
                    self.in_wait -= 1;
                } else {
                    let b = icr!(3, self.inner_stands(buf, from, at, occ));
                    // (debug builds ask the automaton from the place given, too)
                    #[cfg(debug_assertions)]
                    if b == usize::MAX || b != from {
                        let mut r0 = Regs::new();
                        let want = self.eng.as_mut().unwrap().exec(buf, from, usize::MAX, mode, &mut r0, occ);
                        if b == usize::MAX {
                            assert!(!want, "inner: a match without the text");
                        } else {
                            let got = self.eng.as_mut().unwrap().exec(buf, b, usize::MAX, mode, regs, occ);
                            assert_eq!(want, got, "inner: the jump changed the answer");
                            if want && mode != Mode::Bool {
                                let n = if mode == Mode::Span { 1 } else { r0.len() };
                                assert_eq!(r0[..n], regs[..n], "inner: the jump changed the match");
                            }
                        }
                    }
                    if b == usize::MAX {
                        #[cfg(feature = "prof")]
                        {
                            self.prof.0 += 1;
                        }
                        return false;
                    }
                    // (no match begins before `b`, and the literal start stands there)
                    if b != from {
                        from = b;
                        at = b;
                    }
                }
            }
            if self.seq_modes >> (4 + mode as u8) & 1 != 0 && !self.seq_waits() {
                match icr!(4, self.exec_seq_at(buf, from, at, mode, regs, occ)) {
                    Ok(r) => return r,
                    // (no match begins before `b`, and the literal start stands there)
                    Err(b) if b != usize::MAX => {
                        from = b;
                        at = b;
                    }
                    Err(_) => {}
                }
            }
            if !self.pre_whole {
                at = usize::MAX;
            }
        }
        #[cfg(feature = "prof")]
        {
            let t = unsafe { ticks() };
            let r = self.eng.as_mut().unwrap().exec(buf, from, at, mode, regs, occ);
            self.prof.0 += 1;
            self.prof.1 += unsafe { ticks() } - t;
            self.prof.2 += r as u64;
            self.prof_bytes += (buf.len() - from) as u64;
            return r;
        }
        #[cfg(not(feature = "prof"))]
        icr!(5, self.eng.as_mut().unwrap().exec(buf, from, at, mode, regs, occ))
    }
    /// The same by the sequence that the regex is (decided, not anchored,
    /// with a literal start that first stands at `at`): the places the
    /// literal start stands at are tried one after the other.  None: the
    /// sequence gave up (the places tried in vain cost more than the bytes
    /// passed, as in the loop of `s///g`), and the automaton is to answer.
    #[inline(always)]
    fn exec_seq_at(&mut self, buf: &[u8], from: usize, at: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> Result<bool, usize> {
        let k = self.pre_len as usize;
        // (taken out by the loop of `s///g`, whose debug build asks here: the automaton answers)
        let mut q = match self.seq.take() {
            Some(q) => q,
            None => return Err(usize::MAX),
        };

        #[cfg(feature = "prof")]
        let t = unsafe { ticks() };
        let caps = mode == Mode::Caps && q.has_groups();
        if mode == Mode::Caps {
            regs.clear();
            regs.resize(self.nsub + 1, (-1, -1));
        }
        let mut cand = at;
        let mut debt = q.owed();
        let mut last = at;
        let r = loop {
            let tr = if caps { q.attempt::<true>(buf, cand, 0, regs) } else { q.attempt::<false>(buf, cand, k, regs) };
            match tr {
                seq::Tried::End(e) => {
                    match mode {
                        Mode::Bool => {}
                        Mode::Span => {
                            regs.clear();
                            regs.push((cand as isize, e as isize));
                        }
                        Mode::Caps => regs[0] = (cand as isize, e as isize),
                    }
                    last = e;
                    break Ok(true);
                }
                seq::Tried::Never => {
                    last = buf.len();
                    break Ok(false);
                }
                seq::Tried::No(i) => {
                    // (the bytes of the literal start with the rest: the search for the next place reads them again)
                    debt += (i + 1 + SEQ_CAND) as isize;
                    let over = debt * SEQ_DEBT.1 as isize > ((cand - from) * SEQ_DEBT.0 + SEQ_SLACK) as isize;
                    cand = self.starts(buf, cand + 1, k, occ);
                    if cand == usize::MAX {
                        last = buf.len();
                        break Ok(false);
                    }
                    last = cand;
                    if over {
                        // (the automaton goes on from the next place: what was passed is not read again)
                        break Err(cand);
                    }
                }
                seq::Tried::Unknown => break Err(cand),
            }
        };
        q.settle(debt, last - from, r.is_err());
        self.seq = Some(q);
        #[cfg(feature = "prof")]
        if let Ok(r) = r {
            self.prof.0 += 1;
            self.prof.1 += unsafe { ticks() } - t;
            self.prof.2 += r as u64;
            self.prof_bytes += (buf.len() - from) as u64;
        }
        #[cfg(debug_assertions)]
        if let Ok(r) = r {
            let mut r0 = Regs::new();
            let want = self.eng.as_mut().unwrap().exec(buf, from, usize::MAX, mode, &mut r0, occ);
            assert_eq!(want, r, "sequence (literal start): another answer");
            if want && mode != Mode::Bool {
                assert_eq!(r0, *regs, "sequence (literal start): another match");
            }
        }
        r
    }
    /// Does the text that every match holds stand anywhere from `at` (the
    /// first place of the literal start) on: usize::MAX if not, and no
    /// match then.  Otherwise a place before which no match begins: `from`
    /// itself, or, where the regex is its literal start, a loop over one
    /// set of bytes and then the text (`Jump`), the place of the literal
    /// start that the first occurrence of the text belongs to.
    ///
    /// Without a jump, what was found is kept while the buffer is the
    /// same, and a regex whose text mostly stands is asked less and less
    /// (every yes doubles the calls let by, a no ends that).
    #[inline(never)]
    fn inner_stands(&mut self, buf: &[u8], from: usize, at: usize, occ: &Occ) -> usize {
        let i = self.inner.as_mut().unwrap();
        if let Some(j) = &i.jump {
            // An occurrence of the text at p belongs to a match only if
            // the bytes before it, back to the first that the loop cannot
            // take, are the loop's, and the literal start ends right
            // there (its last byte is not the loop's, so it can end
            // nowhere else).  The last byte of the text is not the
            // loop's either: a later occurrence lies past this one, and
            // the match it belongs to begins later.  So the first
            // occurrence that fits gives the leftmost place a match can
            // begin at.
            let k = j.start.len();
            let mut cur = at + k;
            loop {
                let p = match i.finder.find(&buf[cur..]) {
                    Some(x) => cur + x,
                    None => return usize::MAX,
                };
                let mut m = p;
                while m > from + k && parse::set_has(&j.set, buf[m - 1]) {
                    m -= 1;
                }
                if buf[m - k..m] == j.start[..] {
                    return m - k;
                }
                cur = p + 1;
            }
        }
        if i.epoch == occ.epoch() && at >= i.from && (i.at == usize::MAX || at <= i.at) {
            return if i.at != usize::MAX { from } else { usize::MAX };
        }
        let r = i.finder.find(&buf[at..]);
        i.epoch = occ.epoch();
        i.from = at;
        match r {
            Some(x) => {
                i.at = at + x;
                i.backoff = i.backoff.saturating_mul(2).saturating_add(1);
                self.in_wait = i.backoff;
                from
            }
            None => {
                i.at = usize::MAX;
                i.backoff = 0;
                usize::MAX
            }
        }
    }
    /// The same on a pattern space that has grown at its end since it was
    /// last changed otherwise (`N`, `G`): what earlier searches of this
    /// epoch found out is used, and what this one finds out is kept.
    #[inline(never)]
    fn exec_grown(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        let k = self.pre_len as usize;
        let mut at = usize::MAX;
        let ep = occ.epoch();
        if self.seq_modes & SEQ_ANCHORED != 0 && self.seq_modes >> mode as u8 & 1 != 0 && self.en_epoch != ep {
            // An anchored sequence, and the automaton has no search of this
            // epoch to go on from.  The sequence reads the buffer from its
            // start each time, the automaton only what was added: so the
            // sequence is asked once an epoch, and after its "no" the
            // automaton makes the searches of this epoch.
            if from > 0 {
                return false;
            }
            let s = self.seq.as_mut().unwrap();
            if s.missed != ep {
                if s.wait > 0 {
                    s.wait -= 1;
                } else {
                    #[cfg(feature = "prof")]
                    let t = unsafe { ticks() };
                    let r = s.exec_anchored(buf, mode as u8, regs);
                    if let Some(r) = r {
                        #[cfg(feature = "prof")]
                        {
                            self.prof.0 += 1;
                            self.prof.1 += unsafe { ticks() } - t;
                            self.prof.2 += r as u64;
                            self.prof_bytes += buf.len() as u64;
                        }
                        #[cfg(debug_assertions)]
                        {
                            let mut r0 = Regs::new();
                            let e = self.eng.as_mut().unwrap();
                            let keep = e.keep;
                            e.keep = false;
                            let want = e.exec(buf, 0, usize::MAX, mode, &mut r0, occ);
                            e.keep = keep;
                            assert_eq!(want, r, "sequence (grown): another answer");
                            if want && mode != Mode::Bool {
                                assert_eq!(r0, *regs, "sequence (grown): another match");
                            }
                        }
                        if !r {
                            self.seq.as_mut().unwrap().missed = ep;
                        }
                        return r;
                    }
                }
            }
        }
        let mut from = from;
        if self.seq_modes & SEQ_ANCHORED == 0 && k == 0 && self.seq_modes >> mode as u8 & 1 != 0 && self.en_epoch != ep {
            // A sequence that is not anchored, and no search of the
            // automaton of this epoch to go on from: the rule of an
            // anchored one.  The sequence is asked once an epoch; after its
            // "no" the automaton makes the searches of this epoch (and keeps
            // its state for the growth that follows).  Where it gives up,
            // the automaton goes on from the place it came to.
            if let Some(s) = self.seq.as_mut() {
                if s.missed != ep {
                    if s.wait > 0 {
                        s.wait -= 1;
                    } else {
                        #[cfg(feature = "prof")]
                        let t = unsafe { ticks() };
                        match s.exec_from(buf, from, mode as u8, regs, occ) {
                            Some(r) => {
                                #[cfg(feature = "prof")]
                                {
                                    self.prof.0 += 1;
                                    self.prof.1 += unsafe { ticks() } - t;
                                    self.prof.2 += r as u64;
                                    self.prof_bytes += (buf.len() - from) as u64;
                                }
                                #[cfg(debug_assertions)]
                                {
                                    let mut r0 = Regs::new();
                                    let e = self.eng.as_mut().unwrap();
                                    let keep = e.keep;
                                    e.keep = false;
                                    let want = e.exec(buf, from, usize::MAX, mode, &mut r0, occ);
                                    e.keep = keep;
                                    assert_eq!(want, r, "sequence (grown, not anchored): another answer");
                                    if want && mode != Mode::Bool {
                                        assert_eq!(r0, *regs, "sequence (grown, not anchored): another match");
                                    }
                                }
                                if !r {
                                    self.seq.as_mut().unwrap().missed = ep;
                                }
                                return r;
                            }
                            // (no match begins before the place the sequence came to)
                            None => from = s.resume,
                        }
                    }
                }
            }
        }
        if self.en_epoch == ep {
            // (the automaton goes on from where it stood, if this is the same search)
        } else if k != 0 {
            // the literal start is looked for in what was added
            let known = self.np_epoch == ep && from >= self.np_from as usize;
            let q = if known { std::cmp::max(from, self.np_upto.saturating_sub(k - 1)) } else { from };
            at = self.starts_grown(buf, q, k, occ);
            if at == usize::MAX {
                #[cfg(feature = "prof")]
                {
                    self.prof.0 += 1;
                }
                if !known {
                    if from > u32::MAX as usize {
                        return false;
                    }
                    self.np_from = from as u32;
                }
                self.np_epoch = ep;
                self.np_upto = buf.len();
                return false;
            }
            // A decided sequence is tried at the places of the literal
            // start, once an epoch as above: after its "no" the automaton
            // makes the searches of this epoch.
            if self.seq_modes >> (4 + mode as u8) & 1 != 0 && self.seq.as_ref().map_or(false, |s| s.missed != ep) && !self.seq_waits() {
                match self.exec_seq_at(buf, from, at, mode, regs, occ) {
                    Ok(r) => {
                        if !r {
                            self.seq.as_mut().unwrap().missed = ep;
                        }
                        return r;
                    }
                    // (no match begins before `b`, and the literal start stands there)
                    Err(b) if b != usize::MAX => {
                        from = b;
                        at = b;
                    }
                    Err(_) => {}
                }
            }
            if !self.pre_whole {
                at = usize::MAX;
            }
        }
        #[cfg(feature = "prof")]
        let t = unsafe { ticks() };
        let eng = self.eng.as_mut().unwrap();
        let r = eng.exec(buf, from, at, mode, regs, occ);
        if !r && eng.sv.epoch == ep {
            self.en_epoch = ep;
        }
        #[cfg(debug_assertions)]
        if eng.keep {
            // what going on from a kept state found is what a search from the start finds
            let mut regs2 = Regs::new();
            eng.keep = false;
            let r2 = eng.exec(buf, from, usize::MAX, mode, &mut regs2, occ);
            eng.keep = true;
            debug_assert!(r == r2 && (!r || mode == Mode::Bool || *regs == regs2), "resumed {} {:?}, fresh {} {:?}", r, regs, r2, regs2);
        }
        #[cfg(feature = "prof")]
        {
            self.prof.0 += 1;
            self.prof.1 += unsafe { ticks() } - t;
            self.prof.2 += r as u64;
            self.prof_bytes += (buf.len() - from) as u64;
        }
        r
    }
    /// where the first bytes of a match first stand at or after `from`
    /// (usize::MAX: nowhere)
    #[inline(never)]
    fn starts_grown(&self, buf: &[u8], from: usize, k: usize, occ: &mut Occ) -> usize {
        self.starts(buf, from, k, occ)
    }
    #[inline(always)]
    fn starts(&self, buf: &[u8], from: usize, k: usize, occ: &mut Occ) -> usize {
        // (the bytes after the first are compared eight at a time, where
        // eight stand in the buffer: two registers, not one for every byte)
        let want = u64::from_le_bytes(self.pre);
        let mask = u64::MAX >> (8 * (PRE_N - k));
        let mut q = from;
        #[cfg(feature = "prof")]
        unsafe { PROF_PRE[0] += 1; }
        while let Some(i) = occ.next(self.pre[0], buf, q) {
            #[cfg(feature = "prof")]
            unsafe { PROF_PRE[1] += 1; }
            let n = buf.len();
            if let Some(c) = buf.get(i..i + PRE_N) {
                if (u64::from_le_bytes(c.try_into().unwrap()) ^ want) & mask == 0 {
                    return i;
                }
            } else if n >= PRE_N {
                // (the last eight bytes of the buffer, moved down to where `i` is)
                let c = u64::from_le_bytes(buf[n - PRE_N..].try_into().unwrap()) >> (8 * (i + PRE_N - n));
                if n - i >= k && (c ^ want) & mask == 0 {
                    return i;
                }
            } else if at_end(&buf[i..], &self.pre[..k]) {
                return i;
            }
            q = i + 1;
        }
        usize::MAX
    }
    /// (profile) NFA nodes, sets, forward states, width of a row, entries of the forward table
    #[cfg(feature = "prof")]
    pub fn sizes(&self) -> [usize; 5] {
        match &self.eng {
            Some(e) => [e.nfa.st.len(), e.nfa.sets.len(), e.fwd.trans.len() / e.fwd.w, e.fwd.w, e.fwd.trans.len()],
            None => [0; 5],
        }
    }
    #[cfg(feature = "prof")]
    pub fn wf(&self) -> [u64; 8] {
        match &self.eng { Some(e) => e.wf, None => [0; 8] }
    }
    /// (profile) 0 unanchored, 1 only at offset 0, 2 with a back-reference
    /// (icnt) the way `exec` will take: 0 grown, 1 literal start, 2 sequence, 3 the engine; +4 with back-references
    #[cfg(feature = "icnt")]
    pub fn path(&self, mode: Mode, occ: &Occ) -> u8 {
        let p = if occ.grown { 0 } else if self.pre_len != 0 { 1 } else if self.seq_modes >> mode as u8 & 1 != 0 { 2 } else { 3 };
        p + 4 * self.has_backref as u8
    }
    #[cfg(feature = "prof")]
    pub fn kind(&self) -> u8 {
        if self.has_backref { 2 } else if self.eng.as_ref().map_or(false, |e| e.nfa.only_at_zero) { 1 } else { 0 }
    }
    /// A regex that is plain text (`alit`) is answered by the text: `^text`
    /// matches where the buffer begins with it (a search from further on
    /// finds nothing, as `^` does not match there); text anywhere matches at
    /// its leftmost place.  Any other regex is built as before.
    #[inline(never)]
    fn exec_alit(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        let r = self.exec_alit_as(buf, from, mode, regs, occ);
        #[cfg(debug_assertions)]
        if self.eng.is_none() {
            // (debug builds ask the automata of a twin too)
            let mut tw = Regex::new(parse::Parsed { ast: self.ast.clone(), nsub: self.nsub, has_backref: false, nullable_loop: false, backref_unsafe: false, nodes: 0, shape: if self.asserts { parse::SH_ANCHOR } else { 0 } }, self.multiline, self.icase);
            tw.alit = 2;
            let mut r0 = Regs::new();
            let want = tw.exec(buf, from, mode, &mut r0, occ);
            assert_eq!(want, r, "plain text: another answer");
            if want && mode != Mode::Bool {
                assert_eq!(r0[0], regs[0], "plain text: another match");
            }
        }
        r
    }
    #[inline(always)]
    fn exec_alit_as(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        if self.alit == 0 {
            self.alit = 2;
            if !self.multiline && !self.icase && !self.has_backref && self.nsub == 0 && !self.made {
                if let Some(t) = anchored_literal(&self.ast) {
                    self.alit = 1;
                    self.alit_text = Some(t.into_boxed_slice());
                }
            }
            // (text anywhere: looked for by its first bytes, as `build` would
            // have it, `pre`; the rest is compared where they stand)
            if self.alit == 2 && !self.icase && !self.has_backref && self.nsub == 0 && !self.made && !self.asserts {
                let mut t = Vec::new();
                if literal(&self.ast, &mut t) && t.len() >= 2 {
                    let k = t.len().min(PRE_N);
                    self.pre[..k].copy_from_slice(&t[..k]);
                    self.alit = 3;
                    self.alit_text = Some(t.into_boxed_slice());
                }
            }
            if self.alit == 2 {
                self.build();
                return self.exec_as::<false>(buf, from, mode, regs, occ);
            }
        }
        if self.alit == 3 {
            if occ.grown {
                // (the search of a grown buffer goes on from where it stood: the automata's)
                self.pre = [0; PRE_N];
                self.alit = 2;
                self.build();
                return self.exec_as::<false>(buf, from, mode, regs, occ);
            }
            let n = self.alit_text.as_ref().unwrap().len();
            let k = n.min(PRE_N);
            let mut q = from;
            loop {
                if q > buf.len() {
                    return false;
                }
                let at = self.starts(buf, q, k, occ);
                if at == usize::MAX {
                    return false;
                }
                if n <= PRE_N || buf[at..].starts_with(self.alit_text.as_deref().unwrap()) {
                    if mode != Mode::Bool {
                        regs.clear();
                        regs.push((at as isize, (at + n) as isize));
                    }
                    return true;
                }
                q = at + 1;
            }
        }
        let t = self.alit_text.as_deref().unwrap();
        let hit = from == 0 && buf.len() >= t.len() && &buf[..t.len()] == t;
        match mode {
            Mode::Bool => {}
            Mode::Span => {
                if hit {
                    regs.clear();
                    regs.push((0, t.len() as isize));
                }
            }
            Mode::Caps => {
                regs.clear();
                regs.resize(1, (-1, -1));
                if hit {
                    regs[0] = (0, t.len() as isize);
                }
            }
        }
        hit
    }
    #[cold]
    fn build(&mut self) {
        #[cfg(feature = "prof")]
        let _ph = crate::exec::Phase(crate::count::phase(4));
        let nfa = Nfa::new(&self.ast, self.nsub, self.multiline, self.icase);
        let mut fwd = Fwd::new(&nfa, !nfa.only_at_zero);
        if !nfa.only_at_zero && !nfa.has_assert && !self.has_backref {
            let mut lit = Vec::new();
            literal(&self.ast, &mut lit);
            fwd.set_literal(lit);
        }
        let back = Back::new(&nfa);
        // a regex with back-references gets a twin without them (each
        // reference replaced by the body of its group: a superset of the
        // matches), which answers "no match" and bounds the leftmost start
        let relaxed = if self.has_backref {
            let r = relax(&self.ast, &self.ast);
            let rn = Nfa::new(&r, self.nsub, self.multiline, self.icase);
            let mut rf = Fwd::new(&rn, !rn.only_at_zero);
            if !rn.only_at_zero && !rn.has_assert {
                let mut lit = Vec::new();
                literal(&r, &mut lit);
                rf.set_literal(lit);
            }
            let rb = Back::new(&rn);
            Some(Box::new(Engine { far: None, nsub: self.nsub, has_backref: false, fwd: rf, back: rb, nfa: rn, posbuf: Vec::new(), prev: Vec::new(), relaxed: None, bt: None, first: Vec::new(), leave: Vec::new(), minlen: Vec::new(), wstack: Vec::new(), wtrail: Vec::new(), wait: 0, backoff: 0, sv: Saved::default(), keep: false, #[cfg(feature = "prof")] wf: [0; 8] }))
        } else {
            None
        };
        // (the twin's matches are a superset: its literal start serves both)
        let lit = match &relaxed {
            Some(r) => &r.fwd.lit,
            None => &fwd.lit,
        };
        if let Some(l) = lit {
            let k = l.len().min(PRE_N);
            self.pre[..k].copy_from_slice(&l[..k]);
            self.pre_len = k as u8;
            self.pre_whole = k == l.len() && relaxed.is_none();
            // (the regex is that text and nothing else: no group to report,
            // no other way to match)
            self.all_lit = self.pre_whole && self.nsub == 0 && !self.icase && !self.asserts && literal(&self.ast, &mut Vec::new());
        }
        if self.pre_len != 0 && !self.icase {
            if let Some((text, jump)) = inner_literal(&self.ast, if self.pre_whole && !self.has_backref { Some(&self.pre[..self.pre_len as usize]) } else { None }) {
                self.inner = Some(Box::new(Inner { finder: memchr::memmem::Finder::new(&text).into_owned(), jump, epoch: 0, from: 0, at: 0, backoff: 0 }));
                self.has_inner = true;
            }
        }
        self.eng = Some(Box::new(Engine { far: match if self.has_backref && !self.icase { repeat_of(&self.ast) } else { None } { Some(r) => Some(Box::new(Far { rep: Some(r), cand_lo: usize::MAX, ..Far::default() })), None => None }, nsub: self.nsub, has_backref: self.has_backref, fwd, back, nfa, posbuf: Vec::new(), prev: Vec::new(), relaxed, bt: if self.has_backref { Some(Box::default()) } else { None }, first: Vec::new(), leave: Vec::new(), minlen: Vec::new(), wstack: Vec::new(), wtrail: Vec::new(), wait: 0, backoff: 0, sv: Saved::default(), keep: !self.has_backref, #[cfg(feature = "prof")] wf: [0; 8] }));
        if !self.has_backref && !self.made && !self.all_lit {
            self.seq_looked = true;
            if let Some(q) = seq::Seq::new(&self.ast, self.nsub, self.multiline) {
                let m = seq_modes();
                if q.anchored {
                    self.seq_modes = m & 7;
                    if self.seq_modes != 0 {
                        self.seq_modes |= SEQ_ANCHORED;
                        self.seq = Some(Box::new(q));
                    }
                } else if self.pre_len != 0 {
                    // (not anchored: looked for by its literal start, and kept for the loop of `s///g`)
                    if q.det {
                        self.seq_modes = m & 0x70;
                        self.seq = Some(Box::new(q));
                    }
                } else {
                    // (no literal start is looked for where it is one byte
                    // or the regex has an assertion: the sequence looks
                    // for its first byte)
                    self.seq_modes = if m & 0x80 != 0 { m & 7 } else { 0 };
                    if self.seq_modes != 0 || q.det {
                        self.seq = Some(Box::new(q));
                    }
                }
            }
        }
        if self.made {
            self.ast = parse::Ast::Empty;
        }
    }
    /// The regex as a sequence that is not anchored and decided, for a
    /// caller that goes through its matches itself (taken out, and put
    /// back with `put_fuse`).  Looked at when first asked for: few
    /// regexes are.
    #[inline]
    pub fn take_fuse(&mut self) -> Option<Box<seq::Seq>> {
        if !self.seq_looked {
            self.look_fuse();
        }
        match &self.seq {
            Some(q) if !q.anchored && q.det => self.seq.take(),
            _ => None,
        }
    }
    #[inline(never)]
    fn look_fuse(&mut self) {
        self.seq_looked = true;
        if self.has_backref || self.made {
            return;
        }
        if let Some(q) = seq::Seq::new(&self.ast, self.nsub, self.multiline) {
            if !q.anchored && q.det {
                self.seq = Some(Box::new(q));
            }
        }
    }
    #[inline]
    pub fn put_fuse(&mut self, q: Box<seq::Seq>) {
        self.seq = Some(q);
    }
    #[cfg(feature = "prof")]
    pub fn prof_add(&mut self, calls: u64, t: u64, bytes: u64) {
        self.prof.0 += calls;
        self.prof.1 += t;
        self.prof.2 += calls;
        self.prof_bytes += bytes;
    }
    #[cfg(feature = "prof")]
    pub fn prof_ticks() -> u64 {
        unsafe { ticks() }
    }

    /// What decides whether two regexes can share one automaton, and how it
    /// scans: (the M flag, every match starts at offset 0, has an assertion).
    pub fn class(&self) -> (bool, bool, bool) {
        debug_assert!(self.asserts == has_assert(&self.ast));
        (self.multiline, self.asserts && starts_at_zero(&self.ast, self.multiline), self.asserts)
    }
    /// The regex without its groups, each back-reference replaced by the
    /// body of its group: it matches wherever the regex does.
    pub fn loose(&self) -> parse::Ast {
        if self.nsub == 0 && !self.has_backref {
            return self.ast.clone();
        }
        ungroup(&relax(&self.ast, &self.ast))
    }
    /// Does `addr` match every buffer that this regex matches?  Told from
    /// the two trees alone, and only where they are the same tree but for
    /// what is wider in `addr`: a set that holds the other's, a repetition
    /// of a set where this regex has a back-reference to a group made of
    /// bytes of that set (`.*` for `\1`), groups or none.  Then a match of
    /// this regex is, byte for byte, a match of `addr`.  "No" means "not
    /// seen", not "no".
    pub fn implies(&self, addr: &Regex) -> bool {
        self.multiline == addr.multiline && self.icase == addr.icase && !self.made && !addr.made && !addr.has_backref && covers(&addr.ast, &self.ast, &self.ast)
    }
    /// What a search of this regex that finds nothing is taken to cost a
    /// byte of the buffer, in 64ths of a byte taken through a table: by
    /// how the search passes the bytes that start nothing.  (`runs` weighs
    /// one way of passing a stretch of commands against another by it.)
    pub fn weight(&self) -> u32 {
        match &self.eng {
            // (the literal start is looked for before any automaton is read)
            _ if self.pre_len != 0 => 1,
            None if self.alit == 1 || self.alit == 3 => 1,
            None => 32,
            Some(e) if e.has_backref => 64,
            Some(e) => 64 >> e.fwd.wshift,
        }
    }
    /// One regex that matches wherever any of the given ones does (all with
    /// the same M flag).  Only asked whether it matches.
    pub fn union(mut parts: Vec<parse::Ast>, multiline: bool) -> Regex {
        // a balanced tree of alternatives
        while parts.len() > 1 {
            let mut next = Vec::with_capacity(parts.len() / 2 + 1);
            let mut it = parts.into_iter();
            while let Some(a) = it.next() {
                match it.next() {
                    Some(b) => next.push(parse::Ast::Alt(Box::new(a), Box::new(b))),
                    None => next.push(a),
                }
            }
            parts = next;
        }
        Regex {
            #[cfg(feature = "prof")]
            prof: (0, 0, 0, Vec::new()),
            #[cfg(feature = "prof")]
            prof_bytes: 0,
            nsub: 0, asserts: true, ast: parts.pop().unwrap_or(parse::Ast::Empty), multiline, icase: false, has_backref: false, made: true, alit: 0, alit_text: None, eng: None, pre_len: 0, pre: [0; PRE_N], pre_whole: false, all_lit: false, has_inner: false, in_wait: 0, np_from: 0, np_epoch: 0, np_upto: 0, en_epoch: 0, inner: None, seq: None, seq_modes: 0, seq_looked: false }
    }
}

/// A text that every match of a regex holds somewhere past its literal
/// start: where the literal start stands a hundred times and that text
/// nowhere, one search says so, and the hundred starts are not walked.
/// (`s/{v -\([0-9]*46\)|/.../`: `{v -` begins every record, `46|` ends one.)
struct Inner {
    finder: memchr::memmem::Finder<'static>,
    jump: Option<Jump>,
    /// in the buffer of `epoch`, from `from` on, the text first stands at `at` (usize::MAX: nowhere)
    epoch: u64,
    from: usize,
    at: usize,
    /// calls to let by after the next yes
    backoff: u32,
}
/// The regex begins: its literal start, a loop over one set of bytes, the
/// text; neither the last byte of the literal start nor that of the text
/// is in the set.
struct Jump {
    start: Vec<u8>,
    set: parse::Set,
}

/// The longest run of two or more fixed bytes that every match of `t`
/// holds, the run the tree begins with apart.  The tree is read as the
/// sequence it is at the top (groups are their bodies); anything that is
/// not one fixed byte ends a run.  With `jump` asked for: if the tree
/// begins with a run, a loop over one set and a run again, as `Jump` says,
/// that second run is the text (of any length from one byte).
fn inner_literal(t: &parse::Ast, jump: Option<&[u8]>) -> Option<(Vec<u8>, Option<Jump>)> {
    enum It<'a> {
        Byte(u8),
        Loop(&'a parse::Set),
        Other,
    }
    fn flat<'a>(t: &'a parse::Ast, out: &mut Vec<It<'a>>) {
        use parse::Ast::*;
        match t {
            Empty => {}
            Lit(v) => out.extend(v.iter().map(|b| It::Byte(*b))),
            Set(s) => out.push(match parse::one_byte(s) {
                Some(b) => It::Byte(b),
                None => It::Other,
            }),
            Cat(a, b) => {
                flat(a, out);
                flat(b, out);
            }
            Group(_, a, _) => flat(a, out),
            Star(a) => out.push(match &**a {
                Set(s) => It::Loop(s),
                _ => It::Other,
            }),
            _ => out.push(It::Other),
        }
    }
    let mut seq = Vec::new();
    flat(t, &mut seq);
    let run = |from: usize| -> Vec<u8> { seq[from..].iter().map_while(|i| if let It::Byte(b) = i { Some(*b) } else { None }).collect() };
    // (`jump`: the literal start the search knows; it must be this run)
    if let Some(pre) = jump {
        let start = run(0);
        if let (true, Some(It::Loop(set))) = (start[..] == *pre, seq.get(start.len())) {
            let text = run(start.len() + 1);
            if !start.is_empty() && !text.is_empty() && text.len() <= 32 && !parse::set_has(set, *start.last().unwrap()) && !parse::set_has(set, *text.last().unwrap()) {
                return Some((text, Some(Jump { start, set: **set })));
            }
        }
    }
    let mut best = Vec::new();
    let mut at = run(0).len();
    while at < seq.len() {
        let r = run(at);
        if r.len() >= 2 && r.len() > best.len() {
            best = r.clone();
        }
        at += r.len() + 1;
    }
    best.truncate(32);
    if best.is_empty() { None } else { Some((best, None)) }
}

/// For a regex whose top is a sequence with a group of a fixed length
/// (at least one byte, not optional) and later a back-reference to it,
/// the first of the regex, everything between them of a fixed length:
/// the length of what stands before the group if that is fixed (else
/// u32::MAX), the distance from the group's start to the back-reference,
/// the group's length.  Every match has the group's bytes again at that
/// distance (not so without regard to case: not asked then).
fn repeat_of(t: &parse::Ast) -> Option<(u32, u32, u32)> {
    use parse::Ast::*;
    fn width(t: &parse::Ast) -> Option<u32> {
        match t {
            Empty | Assert(_) => Some(0),
            Set(_) => Some(1),
            Lit(v) => u32::try_from(v.len()).ok(),
            Cat(a, b) => width(a)?.checked_add(width(b)?),
            Alt(a, b) => {
                let (x, y) = (width(a)?, width(b)?);
                if x == y { Some(x) } else { None }
            }
            Group(_, a, _) => width(a),
            Star(_) | Backref(_) => None,
        }
    }
    /// what is known at one place of the sequence
    struct At {
        /// the bytes before it, or u32::MAX
        before: u32,
        /// per group that stands at a fixed distance behind: what was
        /// before it, the distance, its length (none: a length of 0)
        open: [(u32, u32, u32); 10],
        out: Option<(u32, u32, u32)>,
    }
    fn inner(t: &parse::Ast, top: bool, open: &mut [(u32, u32, u32); 10]) {
        match t {
            Cat(a, b) | Alt(a, b) => {
                inner(a, false, open);
                inner(b, false, open);
            }
            Star(a) => inner(a, false, open),
            Group(g, a, opt) => {
                if !top || *opt {
                    open[*g].2 = 0;
                }
                inner(a, false, open);
            }
            _ => {}
        }
    }
    /// the items of the sequence in their order; false: the first
    /// back-reference is met, nothing more to read
    fn go(t: &parse::Ast, at: &mut At) -> bool {
        match t {
            Cat(a, b) => go(a, at) && go(b, at),
            Backref(g) => {
                let (k0, d, l) = at.open[*g];
                if l != 0 {
                    at.out = Some((k0, d, l));
                }
                false
            }
            x => {
                match width(x) {
                    Some(w) => {
                        for o in at.open.iter_mut() {
                            o.1 = o.1.saturating_add(w);
                        }
                        // (a group inside it is not one of the sequence)
                        inner(x, true, &mut at.open);
                        if let Group(g, _, false) = x {
                            at.open[*g] = (at.before, w, w);
                        }
                        at.before = if at.before == u32::MAX { u32::MAX } else { at.before.saturating_add(w) };
                    }
                    None => {
                        // (a length that is not fixed, a group of the same
                        // number inside it or not: nothing behind it stands
                        // at a fixed distance)
                        at.open = [(0, 0, 0); 10];
                        at.before = u32::MAX;
                    }
                }
                true
            }
        }
    }
    let mut at = At { before: 0, open: [(0, 0, 0); 10], out: None };
    go(t, &mut at);
    at.out.filter(|&(k0, d, _)| d < u32::MAX / 2 && (k0 == u32::MAX || k0 < u32::MAX / 2))
}

/// The first bit set at or after `from`, of the bits of the places up to `len`.
#[inline]
fn next_bit(bits: &[u64], from: usize, len: usize) -> Option<usize> {
    if from > len {
        return None;
    }
    let mut w = from / 64;
    let mut x = bits[w] & (u64::MAX << (from % 64));
    loop {
        if x != 0 {
            return Some(w * 64 + x.trailing_zeros() as usize);
        }
        w += 1;
        if w >= bits.len() {
            return None;
        }
        x = bits[w];
    }
}

/// The first place at or after `i` where the `l` bytes there stand again
/// `d` bytes on.
#[inline(never)]
fn find_repeat(buf: &[u8], mut i: usize, d: usize, l: usize) -> Option<usize> {
    let n = buf.len();
    if n < d + l {
        return None;
    }
    // (the last place the bytes can stand twice from)
    let last = n - d - l;
    while i <= last {
        if i + d + 8 <= n {
            // eight places at a time: a byte of zero where the two are the same
            let a = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
            let b = u64::from_le_bytes(buf[i + d..i + d + 8].try_into().unwrap());
            let x = a ^ b;
            let z = x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080;
            if z == 0 {
                i += 8;
                continue;
            }
            i += (z.trailing_zeros() / 8) as usize;
            if i > last {
                return None;
            }
        } else if buf[i] != buf[i + d] {
            i += 1;
            continue;
        }
        // (the first byte is the same)
        let mut k = 1;
        while k < l && buf[i + k] == buf[i + d + k] {
            k += 1;
        }
        if k == l {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// `pre` stands at the start of `rest`, the last bytes of a buffer.
#[cold]
#[inline(never)]
fn at_end(rest: &[u8], pre: &[u8]) -> bool {
    rest.len() >= pre.len() && rest[..pre.len()] == *pre
}

/// The bytes every match of `t` begins with, appended to `out`.  true: `t`
/// matches exactly those bytes, so what follows `t` goes on from there.
/// `^` (no M) followed by literal text and nothing else: the text
fn anchored_literal(t: &parse::Ast) -> Option<Vec<u8>> {
    use parse::Ast::*;
    fn flat<'a>(t: &'a parse::Ast, out: &mut Vec<&'a parse::Ast>) {
        match t {
            Cat(a, b) => {
                flat(a, out);
                flat(b, out);
            }
            _ => out.push(t),
        }
    }
    let mut parts = Vec::new();
    flat(t, &mut parts);
    match parts.first() {
        Some(Assert(parse::Assert::Bol)) => {}
        _ => return None,
    }
    let mut text = Vec::new();
    for p in &parts[1..] {
        match p {
            Lit(v) => text.extend_from_slice(v),
            Set(st) => match parse::one_byte(st) {
                Some(c) => text.push(c),
                None => return None,
            },
            Empty => {}
            _ => return None,
        }
    }
    Some(text)
}
fn literal(t: &parse::Ast, out: &mut Vec<u8>) -> bool {
    use parse::Ast::*;
    match t {
        Empty => true,
        Set(s) => match parse::one_byte(s) {
            Some(c) => {
                out.push(c);
                true
            }
            None => false,
        },
        Lit(v) => {
            out.extend_from_slice(v);
            true
        }
        Cat(a, b) => literal(a, out) && literal(b, out),
        Group(_, a, _) => literal(a, out),
        Alt(a, b) => {
            let (mut la, mut lb) = (Vec::new(), Vec::new());
            let whole = literal(a, &mut la) & literal(b, &mut lb);
            let n = la.iter().zip(lb.iter()).take_while(|(x, y)| x == y).count();
            out.extend_from_slice(&la[..n]);
            whole && la.len() == n && lb.len() == n
        }
        Star(_) | Assert(_) | Backref(_) => false,
    }
}

fn has_assert(t: &parse::Ast) -> bool {
    use parse::Ast::*;
    match t {
        Cat(a, b) | Alt(a, b) => has_assert(a) || has_assert(b),
        Star(a) | Group(_, a, _) => has_assert(a),
        Assert(_) => true,
        _ => false,
    }
}

fn ungroup(t: &parse::Ast) -> parse::Ast {
    use parse::Ast::*;
    match t {
        Cat(a, b) => Cat(Box::new(ungroup(a)), Box::new(ungroup(b))),
        Alt(a, b) => Alt(Box::new(ungroup(a)), Box::new(ungroup(b))),
        Star(a) => Star(Box::new(ungroup(a))),
        Group(_, a, _) => ungroup(a),
        x => x.clone(),
    }
}

fn find_group<'a>(t: &'a parse::Ast, g: usize) -> Option<&'a parse::Ast> {
    use parse::Ast::*;
    match t {
        Cat(a, b) | Alt(a, b) => find_group(a, g).or_else(|| find_group(b, g)),
        Star(a) => find_group(a, g),
        Group(i, a, _) => {
            if *i == g {
                Some(a)
            } else {
                find_group(a, g)
            }
        }
        _ => None,
    }
}

/// Is every string of `b` (a part of the regex `root`), where it stands, a
/// string of `a` (see `Regex::implies`)?
fn covers(a: &parse::Ast, b: &parse::Ast, root: &parse::Ast) -> bool {
    use parse::Ast::*;
    match (a, b) {
        (Group(_, x, _), _) => covers(x, b, root),
        (_, Group(_, y, _)) => covers(a, y, root),
        (Empty, Empty) => true,
        (Set(x), Set(y)) => (0..4).all(|i| y[i] & !x[i] == 0),
        (Lit(x), Lit(y)) => x == y,
        (Cat(a1, a2), Cat(b1, b2)) | (Alt(a1, a2), Alt(b1, b2)) => covers(a1, b1, root) && covers(a2, b2, root),
        (Star(x), Star(y)) => covers(x, y, root),
        (Assert(x), Assert(y)) => x == y,
        (Star(x), Backref(g)) => match (&**x, find_group(root, *g)) {
            (Set(s), Some(body)) => {
                let mut all = [0u64; 4];
                bytes_of(body, &mut all) && (0..4).all(|i| all[i] & !s[i] == 0)
            }
            _ => false,
        },
        _ => false,
    }
}

/// The bytes the strings of `t` are made of, added to `out`; false: not
/// told (a back-reference inside).
fn bytes_of(t: &parse::Ast, out: &mut parse::Set) -> bool {
    use parse::Ast::*;
    match t {
        Empty | Assert(_) => true,
        Set(s) => {
            for i in 0..4 {
                out[i] |= s[i];
            }
            true
        }
        Lit(v) => {
            for &c in v {
                parse::set_add(out, c);
            }
            true
        }
        Cat(a, b) | Alt(a, b) => bytes_of(a, out) && bytes_of(b, out),
        Star(a) | Group(_, a, _) => bytes_of(a, out),
        Backref(_) => false,
    }
}

fn relax(t: &parse::Ast, root: &parse::Ast) -> parse::Ast {
    use parse::Ast::*;
    match t {
        Cat(a, b) => Cat(Box::new(relax(a, root)), Box::new(relax(b, root))),
        Alt(a, b) => Alt(Box::new(relax(a, root)), Box::new(relax(b, root))),
        Star(a) => Star(Box::new(relax(a, root))),
        Group(i, a, o) => Group(*i, Box::new(relax(a, root)), *o),
        Backref(g) => match find_group(root, *g) {
            // the text of the group again, but not where the group stood:
            // its assertions held there and need not hold here
            Some(b) => strip(&relax(b, root)),
            None => Empty,
        },
        x => x.clone(),
    }
}

fn strip(t: &parse::Ast) -> parse::Ast {
    use parse::Ast::*;
    match t {
        Cat(a, b) => Cat(Box::new(strip(a)), Box::new(strip(b))),
        Alt(a, b) => Alt(Box::new(strip(a)), Box::new(strip(b))),
        Star(a) => Star(Box::new(strip(a))),
        Group(i, a, o) => Group(*i, Box::new(strip(a)), *o),
        Assert(_) => Empty,
        x => x.clone(),
    }
}

/// Where bytes stand in the buffer the regexes are run on, as far as the
/// searches so far have found out: a script asks about one pattern space
/// many times between two changes of it (a chain of addresses, each
/// regex looking for the byte its matches start with), and the second
/// search for a byte need not read the buffer again.  Whoever changes the
/// buffer says so (`changed`); nothing is looked for that a search
/// without this memory would not have looked for.
pub struct Occ {
    /// Counts the changes told by `changed`.  A pattern space that has
    /// only grown at its end (`N`, `G`) is not changed in this sense: what
    /// is known of its bytes stays true, and a regex that has failed on it
    /// goes on from where it stood (see `Saved`).
    /// (its low half, which is also the stamp of what is known of a byte
    /// and never 0, and its high half)
    ver: u32,
    hi: u32,
    /// the buffer has grown at its end in this epoch: only then is anything
    /// kept for going on (a search on a buffer that never grows pays nothing)
    pub grown: bool,
    e: Box<[OccE; 256]>,
}
/// Of one byte: its first `n` places, which are all it has below `upto`.
#[derive(Clone, Copy)]
struct OccE {
    stamp: u32,
    upto: u32,
    n: u32,
    pos: [u32; OCC_N],
}
const OCC_N: usize = 5;
impl Occ {
    pub fn new() -> Occ {
        Occ { ver: 1, hi: 0, grown: false, e: Box::new([OccE { stamp: 0, upto: 0, n: 0, pos: [0; OCC_N] }; 256]) }
    }
    /// the buffer is another one now, or the same with other bytes
    #[inline]
    pub fn changed(&mut self) {
        self.ver = self.ver.wrapping_add(1);
        self.grown = false;
        if self.ver == 0 {
            self.wrapped();
        }
    }
    #[cold]
    fn wrapped(&mut self) {
        for e in self.e.iter_mut() {
            e.stamp = 0;
        }
        self.ver = 1;
        self.hi += 1;
    }
    /// the count of the changes told by `changed`
    #[inline]
    pub fn epoch(&self) -> u64 {
        (self.hi as u64) << 32 | self.ver as u64
    }
    /// the first place of `b` in `buf` at or after `from`
    #[inline]
    pub fn next(&mut self, b: u8, buf: &[u8], from: usize) -> Option<usize> {
        let r = self.next0(b, buf, from);
        debug_assert_eq!(r, memchr::memchr(b, &buf[from..]).map(|i| i + from));
        r
    }
    #[inline(always)]
    fn next0(&mut self, b: u8, buf: &[u8], from: usize) -> Option<usize> {
        let len = buf.len();
        if len >= u32::MAX as usize {
            return memchr::memchr(b, &buf[from..]).map(|i| i + from);
        }
        let e = &mut self.e[b as usize];
        let ver = self.ver;
        if e.stamp != ver {
            e.stamp = ver;
            e.upto = 0;
            e.n = 0;
        }
        for i in 0..e.n as usize {
            if e.pos[i] as usize >= from {
                return Some(e.pos[i] as usize);
            }
        }
        // (no place listed is left: there is none below `upto`)
        let upto = e.upto as usize;
        let start = std::cmp::max(from, upto);
        if start >= len {
            return None;
        }
        #[cfg(feature = "prof")]
        unsafe { PROF_PRE[2] += 1; PROF_PRE[3] += (start == upto) as u64; }
        match find::at::<1>([b; 3], buf, start) {
            Some(i) => {
                #[cfg(feature = "prof")]
                unsafe { PROF_PRE[4] += i as u64; }
                let q = start + i;
                if start == upto && (e.n as usize) < OCC_N {
                    e.pos[e.n as usize] = q as u32;
                    e.n += 1;
                    e.upto = q as u32 + 1;
                }
                Some(q)
            }
            None => {
                if start == upto {
                    e.upto = len as u32;
                }
                None
            }
        }
    }
}

/// multiplicative hasher: the small integer keys of the backtracker, the
/// texts of the script's regexes
#[derive(Default, Clone, Copy)]
pub struct Fx(u64);
impl std::hash::Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        let mut c = b.chunks_exact(8);
        for w in &mut c {
            self.write_u64(u64::from_le_bytes(w.try_into().unwrap()));
        }
        for &x in c.remainder() {
            self.write_u64(x as u64);
        }
    }
    fn write_u64(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517cc1b727220a95);
    }
    fn write_u32(&mut self, x: u32) {
        self.write_u64(x as u64);
    }
    fn write_usize(&mut self, x: usize) {
        self.write_u64(x as u64);
    }
    fn write_isize(&mut self, x: isize) {
        self.write_u64(x as u64);
    }
}
pub type FxB = std::hash::BuildHasherDefault<Fx>;

/// A search can be made with the twin asked first or without it, and
/// which is the cheaper is not known beforehand: the twin's call costs,
/// and what it tells (no match; where one starts; where the longest
/// ends) saves steps of the search or does not.  So both are measured:
/// what a search cost each way when last tried (`avg`, in steps, the
/// twin's call counted in; 0: not yet), and the cheaper is taken
/// (`pick`: without the twin).  The steps spent are summed (`credit`),
/// and when they come to eight times what the other way cost, twice
/// over for every trial that changed nothing (`sure`, at most BT_SURE),
/// one search is measured as it is and the next is made the other way
/// (`trial`): a trial costs a small part of what is spent, and a regex
/// whose buffers change is asked again in time.
#[derive(Default, Clone, Copy)]
struct Two {
    avg: [u32; 2],
    credit: u64,
    /// (0 while a search is to be measured: the first two, and a trial's)
    limit: u64,
    sure: u8,
    known: bool,
    trial: bool,
    pick: bool,
    /// the next search is made without the twin
    now: bool,
}
impl Two {
    /// true: without the twin
    #[inline]
    fn alone(&self) -> bool {
        self.now
    }
    /// a search made the one way (`alone`) or the other has cost this many steps
    #[inline]
    fn paid(&mut self, alone: bool, cost: u64) {
        self.credit = self.credit.wrapping_add(cost);
        if self.credit >= self.limit {
            self.measured(alone, cost);
        }
    }
    #[cold]
    #[inline(never)]
    fn measured(&mut self, alone: bool, cost: u64) {
        let c = cost.min(u32::MAX as u64 / 4) as u32;
        let a = &mut self.avg[alone as usize];
        *a = if *a == 0 { c + 1 } else { (*a + c + 1) / 2 };
        if self.known && !self.trial {
            // (what the way taken costs now; the other way next)
            self.trial = true;
            self.now = !self.pick;
            self.limit = 0;
            return;
        }
        if self.avg[0] == 0 || self.avg[1] == 0 {
            // (the first search with the twin, the second without)
            self.now = self.avg[0] != 0;
            return;
        }
        let pick = self.avg[1] <= self.avg[0];
        if self.trial && pick == self.pick {
            self.sure = (self.sure + 1).min(BT_SURE);
        } else {
            self.sure = 0;
        }
        self.known = true;
        self.pick = pick;
        self.now = pick;
        self.trial = false;
        self.credit = 0;
        self.limit = ((self.avg[!pick as usize] as u64 * 8) << self.sure).max(1);
    }
}

/// What a regex with back-references keeps besides the state of its
/// search, once more is known of it or of a buffer than its twin tells
/// (apart from the engine, and made when first needed: an engine without
/// it stays as small as it was).
#[derive(Default)]
struct Far {
    /// see `repeat_of`: (the bytes before the group, or u32::MAX; the
    /// distance of the back-reference from its group; the group's length)
    rep: Option<(u32, u32, u32)>,
    /// the backward automaton of `starts_all`, made when first asked for
    ball: Option<Box<Back>>,
    /// The twin of any other regex is asked for the leftmost start too,
    /// once for every place a search fails at.  `tw_spent`: the bytes it
    /// has read on the buffer `tw_key` (the epoch, where the buffer is,
    /// its length), a call counted as BT_TWIN bytes more.
    tw_key: (u64, usize, usize),
    tw_spent: u64,
    /// one bit a place of the buffer `cand_key`, from `cand_lo` on: a
    /// match of the twin begins there
    cand: Vec<u64>,
    cand_key: (u64, usize, usize),
    cand_lo: usize,
    /// a search from such a place, with the twin asked for the longest
    /// end (or for a no, or a later start) or without it
    two: Two,
}

#[derive(Default)]
struct BtState {
    /// The twin of a regex that can only match at the start of the buffer
    /// is asked for two things, a no and the longest end.  While it gives
    /// neither (`tw_streak` answers in a row, more than `tw_need`), calls
    /// are made without it, twice as many after every answer of no use
    /// (`tw_wait` to go, of `tw_backoff`); a search without it that cost
    /// more than its pass over the buffer doubles `tw_need`.
    tw_wait: u32,
    tw_backoff: u32,
    tw_need: u32,
    tw_streak: u32,
    memo: HashSet<(u32, u32, u32), FxB>,
    /// the entries of `memo` made by `Bt::mark`: not counted against the room
    marks: usize,
    /// the registers of the key (and of the copy, where it is read) one
    /// after the other: the two halves are of one length, so the whole is
    /// unambiguous
    intern: HashMap<Box<[(isize, isize)]>, u32, FxB>,
    /// scratch for the key being looked up (no allocation unless it is new)
    ikey: Vec<(isize, isize)>,
    /// the next number `intern` gives out (never one given before in the same search)
    next_id: u32,
    /// (loop, the end of its run, id) -> the lowest place the loop has been
    /// entered at: every way out from there to the end has been started
    cover: HashMap<(u32, u32, u32), u32, FxB>,
    /// how many entries `memo`, `cover` and `intern` may hold together
    /// before it is asked whether they pay (`Bt::full`); how many there
    /// were when it was last asked; the paths they have cut short since
    lim: usize,
    base: usize,
    paid: usize,
    /// the forks of the NFA (0: not counted yet)
    forks: usize,
    /// the places of the buffer a search can stand at
    room0: usize,
    /// the groups whose registers what is still to come can depend on
    /// (bit g: group g + 1), and whether the copy of the registers is read
    key_mask: u64,
    track: bool,
    /// per node: for a fork whose first way only ever comes back to the
    /// fork (a loop), the groups opened on the way round; u64::MAX otherwise
    heads: Vec<u64>,
    /// what the last search for a loop's way out found: the bytes looked
    /// for, and that their first place at or after `ahead_from` is
    /// `ahead_at` (usize::MAX: none before the bound)
    ahead: Vec<u8>,
    /// the same for the bytes behind a second loop: the first place of
    /// `far` at or after `far_from` is `far_at`
    far: Vec<u8>,
    far_from: usize,
    far_at: usize,
    lv_wait: u32,
    lv_backoff: u32,
    ahead_from: usize,
    ahead_at: usize,
    regs: Regs,
    prev: Regs,
    best: Regs,
    /// undo log: before each change of the registers, their old values
    /// (where the copy is never read, `track` false: only the register
    /// that changes, and which it is)
    trail: Vec<(isize, isize)>,
    trail_id: Vec<u32>,
    trail_g: Vec<u32>,
    /// per NFA node: the bytes one of which must come next for a path from
    /// the node to get anywhere, and whether it may get somewhere without
    /// one (through an assertion, a back-reference or to the end)
    first: Vec<(parse::Set, u8)>,
    /// per NFA node that is a loop over one set of bytes: the bytes the
    /// loop takes and what follows it cannot, and how the first other byte
    /// is found
    loops: Vec<BtLoop>,
    /// scratch: the bytes that must follow the way out of a loop
    needle: Vec<u8>,
    found: Vec<u32>,
    /// the searcher for the bytes behind a loop made last, and for what:
    /// the rounds of one loop ask for the same bytes again and again, and
    /// making a searcher costs what a search of a few hundred bytes does
    finder: Option<(Vec<u8>, Option<memchr::memmem::Finder<'static>>)>,
    /// per NFA node: for the end of a group that every way on to the end
    /// of the regex reads again by a back-reference, after a way that can
    /// be long, the fewest bytes before the back-reference, with AGAIN_END
    /// where that back-reference must end the buffer; u32::MAX for every
    /// other node (see `recurs`)
    again: Vec<u32>,
    /// some node of `again` has AGAIN_END: `zr` is made beside `zs`
    again_end: bool,
    /// the start of a group whose text was asked for again (`recurs`), and
    /// how many times in this search; for the start asked for twice, from
    /// each place on, the longest text from that start that stands again
    /// there or later (`zs` empty: not made)
    z_at: usize,
    z_asked: u32,
    zs: Vec<u32>,
    /// the Z-function itself (before the maximum), where `again_end`
    zr: Vec<u32>,
}

struct BtLoop {
    /// how the first byte is found that the loop cannot take or the way
    /// out can (LV_NONE: no loop over one set, or its way out may need no byte)
    kind: u8,
    b: [u8; 3],
    set: parse::Set,
    /// the same for the first byte the loop cannot take (LV_NONE: no loop over one set)
    rkind: u8,
    rb: [u8; 3],
    rset: parse::Set,
    /// a loop that is not over one set of bytes, and no optional group can
    /// be empty: `can_leave` is asked
    head: bool,
    /// what `needle` would say of the way out, where the registers have no
    /// part in it: NK_ASK (a back-reference may add its text), NK_NONE (no
    /// byte known), NK_ONE (the one byte `nb`), NK_MORE (more than one)
    nk: u8,
    nb: u8,
}
const NK_ASK: u8 = 0;
const NK_NONE: u8 = 1;
const NK_ONE: u8 = 2;
const NK_MORE: u8 = 3;

/// The bytes that must stand where the way `b` is taken, as `Bt::needle`
/// finds them, when no register is read on the way (None: one may be).
fn bt_fixed(nfa: &Nfa, mut b: u32, track: bool) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut touched = 0u64;
    while out.len() < 256 {
        match nfa.st[b as usize] {
            St::Eps(nx) => b = nx,
            St::Open(g, nx) => {
                touched |= 1 << (g & 63);
                b = nx;
            }
            St::Close(g, opt, nx) => {
                touched |= if opt && track { u64::MAX } else { 1 << (g & 63) };
                b = nx;
            }
            St::Byte(set, nx) => match parse::one_byte(&nfa.sets[set as usize]) {
                Some(c) => {
                    out.push(c);
                    b = nx;
                }
                None => break,
            },
            St::Backref(g, _) => {
                if nfa.icase || touched >> (g & 63) & 1 != 0 {
                    break;
                }
                return None;
            }
            _ => break,
        }
    }
    Some(out)
}

/// The memory of a search is keyed by the registers as far as what is to
/// come can depend on them.  The registers are read by a back-reference
/// (both ends of its group) and at the end of a group (its start: an
/// empty round of an optional group puts all registers back from the copy
/// made at the last end that was not empty; and whether that copy is
/// made).  A group that cannot be empty always takes the first branch
/// there, whatever its start.  So: without an optional group that can be
/// empty the copy is never read, and the key is the groups that a
/// back-reference names; with one, the key is those and the groups that
/// can be empty, in the registers and in the copy (each step keeps the
/// key a function of the key before).  What a path leaves in the other
/// registers changes its own answer only, and a place reached again with
/// the same key has no end that the first visit did not find.
/// (Keyed by all registers, `\(.*\n\)*` made a new key of every round and
/// the memory grew with the cube of the buffer.)
fn bt_key(nfa: &Nfa) -> (u64, bool) {
    if nfa.nsub > 63 {
        return (u64::MAX, nfa.has_opt);
    }
    let mut refd = 0u64;
    let mut empty = 0u64;
    let mut track = false;
    let mut seen = vec![u32::MAX; nfa.st.len()];
    let mut stack = Vec::new();
    for (i, s) in nfa.st.iter().enumerate() {
        match *s {
            St::Backref(g, _) => refd |= 1 << g,
            St::Open(g, nx) => {
                stack.clear();
                stack.push(nx);
                while let Some(x) = stack.pop() {
                    if seen[x as usize] == i as u32 {
                        continue;
                    }
                    seen[x as usize] = i as u32;
                    match nfa.st[x as usize] {
                        St::Close(h, opt, _) if h == g => {
                            empty |= 1 << g;
                            track |= opt;
                        }
                        St::Eps(nx) | St::Assert(_, nx) | St::Open(_, nx) | St::Close(_, _, nx) | St::Backref(_, nx) => stack.push(nx),
                        St::Split(a, b) => {
                            stack.push(a);
                            stack.push(b);
                        }
                        St::Byte(..) | St::Match => {}
                    }
                }
            }
            _ => {}
        }
    }
    if track { (refd | empty, true) } else { (refd, false) }
}

/// The forks that are loops: no way from the first branch to the end of
/// the regex but through the fork again.  Every path from such a fork
/// leaves it by its second branch, at this place or a later one.
fn bt_heads(nfa: &Nfa) -> Vec<u64> {
    let n = nfa.st.len();
    let mut out = vec![u64::MAX; n];
    let mut seen = vec![u32::MAX; n];
    let mut stack = Vec::new();
    'nodes: for (i, s) in nfa.st.iter().enumerate() {
        if let St::Split(a, _) = *s {
            let mut groups = 0u64;
            stack.clear();
            stack.push(a);
            while let Some(x) = stack.pop() {
                if x as usize == i || seen[x as usize] == i as u32 {
                    continue;
                }
                seen[x as usize] = i as u32;
                match nfa.st[x as usize] {
                    St::Match => continue 'nodes,
                    St::Open(g, nx) | St::Close(g, _, nx) => {
                        if g > 62 {
                            continue 'nodes;
                        }
                        groups |= 1 << g;
                        stack.push(nx);
                    }
                    St::Byte(_, nx) | St::Eps(nx) | St::Assert(_, nx) | St::Backref(_, nx) => stack.push(nx),
                    St::Split(a, b) => {
                        stack.push(a);
                        stack.push(b);
                    }
                }
            }
            out[i] = groups;
        }
    }
    out
}

/// The memory of a search is bounded by the buffer and by what it is
/// worth.  It has room for one entry for every fork of the regex at every
/// place of the buffer: what a search needs whose registers never change,
/// so such a search forgets nothing.  (Entries are places seen at a fork,
/// runs covered from a fork, and registers named.)  When the room is full,
/// the registers have changed: if, since this was last asked, the memory
/// has cut short at least as many paths as it has taken entries, the room
/// is doubled; if not, the memory is emptied and the room stays.
/// Forgetting costs time, never the answer.  A search whose keys are all
/// new stays in the first room; one that lives by its memory keeps all of
/// it.  No constant: a quarter of the room and four times the room, and a
/// quarter and four times the paths asked for an entry, were measured.
const BT_ROOM: (usize, usize) = (1, 1);
const BT_PAY: (usize, usize) = (1, 1);
/// instructions that one step of the search stands for, where work that
/// is not a step is counted in steps (measured at 4 and at 64 too)
const BT_STEP: usize = 16;
/// the bytes behind a loop from which the searcher for them is kept for
/// the next round (measured at 8 and at 128 too)
const BT_KEEP: usize = 32;
/// the bytes a search for the way out of a loop reads for the price of
/// the step that asks it (measured at 64 and at 1,024 too)
const BT_SCAN: usize = 256;
/// the steps a search is given without the memory, as a part of the nodes
/// times the places (no constant: measured at a quarter and at four times)
const BT_ALONE: (u64, u64) = (1, 1);
/// instructions of a call of the twin before its first byte (the twin of
/// a short buffer costs this, not its bytes; measured at 128 and 2048 too)
const BT_TWIN: u64 = 512;
/// The twin's calls for a start on one buffer come to this many passes
/// over the rest of it before the pass for all starts is made: the pass
/// is a loss where no start is asked for after it, and that loss is this
/// part of what the calls had cost (measured at 1 and at 16 too).
const BT_PASS: u64 = 4;
/// see `Two`: a trial of the dearer way is at the least this many
/// doublings apart (measured at 2 and at 10 too)
const BT_SURE: u8 = 6;
/// the registers have no name: the memory is not in use, or was not when
/// they were put on the trail
const BT_NO_ID: u32 = u32::MAX;

fn bt_loops(nfa: &Nfa, first: &[(parse::Set, u8)]) -> Vec<BtLoop> {
    let mut out: Vec<BtLoop> = (0..nfa.st.len()).map(|_| BtLoop { kind: LV_NONE, b: [0; 3], set: [0; 4], rkind: LV_NONE, rb: [0; 3], rset: [0; 4], head: false, nk: NK_ASK, nb: 0 }).collect();
    let how = |set: &parse::Set| {
        let k: u32 = set.iter().map(|w| w.count_ones()).sum();
        let mut b = [0u8; 3];
        if k < 253 {
            return (LV_SET, b);
        }
        let mut j = 0;
        for c in 0..=255u8 {
            if !parse::set_has(set, c) {
                b[j] = c;
                j += 1;
            }
        }
        (LV_ALL + j as u8, b)
    };
    for (i, s) in nfa.st.iter().enumerate() {
        if let St::Split(a, b) = *s {
            if let St::Byte(set, back) = nfa.st[a as usize] {
                if back as usize == i {
                    let set = &nfa.sets[set as usize];
                    let l = &mut out[i];
                    l.rset = *set;
                    (l.rkind, l.rb) = how(set);
                    let f = &first[b as usize];
                    if f.1 == 0 {
                        for j in 0..4 {
                            l.set[j] = set[j] & !f.0[j];
                        }
                        (l.kind, l.b) = how(&l.set);
                    }
                }
            }
        }
    }
    out
}

/// (what every call reads comes first: a long script has thousands of
/// these, and each call finds its own cold)
#[repr(C)]
struct Engine {
    has_backref: bool,
    nsub: usize,
    fwd: Fwd,
    nfa: Nfa,
    back: Back,
    relaxed: Option<Box<Engine>>,
    /// (of a regex with back-references only)
    far: Option<Box<Far>>,
    /// (only of a regex with back-references: the others stay small)
    bt: Option<Box<BtState>>,
    posbuf: Vec<u32>,
    prev: Regs,
    /// for the walk without the backward pass: what `firsts` says, and how
    /// many matches to let go by before it is tried again (doubled each
    /// time it has to give up)
    first: Vec<(parse::Set, u8)>,
    leave: Vec<Leave>,
    /// per NFA node: the bytes of the shortest way from it to the end of the regex
    minlen: Vec<u32>,
    wstack: Vec<Frame>,
    wtrail: Vec<(u32, (isize, isize))>,
    wait: u32,
    backoff: u32,
    sv: Saved,
    /// a search may go on from `sv`, and leaves it behind when it fails
    /// (not the automaton of a regex with a back-reference, nor its twin)
    keep: bool,
    #[cfg(feature = "prof")]
    pub wf: [u64; 8],
}

/// Where a search that found no match stood at the end of the buffer: the
/// state of the forward automaton before the end, and what was known of
/// the start of its oldest group.  While the buffer only grows at its end
/// (the same epoch of `Occ`) the same search goes on from there and reads
/// only what was added: the state after a byte does not depend on what
/// follows it (an assertion at the old end is decided by the transition on
/// the next byte, which is now made).  A dead state stays dead.  Where the
/// search stood idle looking for a literal start, it looks again from so
/// far back that a literal across the old end is found.
#[derive(Clone, Copy, Default)]
struct Saved {
    epoch: u64,
    len: usize,
    from: usize,
    gstart: usize,
    s: u32,
    gknown: bool,
}

/// The state of the backtracker: every engine of a regex with
/// back-references has it from its making (`exec_bt` and what it calls
/// are reached by no other).
#[inline(always)]
fn bts(bt: &mut Option<Box<BtState>>) -> &mut BtState {
    debug_assert!(bt.is_some());
    match bt {
        Some(b) => b,
        // SAFETY: made with `Some` whenever `has_backref`, and never taken
        None => unsafe { std::hint::unreachable_unchecked() },
    }
}

impl Engine {
    /// Search `buf` for the leftmost-longest match starting at or after `from`.
    /// `at`: where the literal start of the regex first stands at or after
    /// `from`, if the caller has looked (usize::MAX: it has not).
    #[inline(never)]
    fn exec(&mut self, buf: &[u8], from: usize, mut at: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        if self.has_backref {
            return self.exec_bt(buf, from, mode, regs, occ);
        }
        let nfa = &self.nfa;
        // (what a call needs of the NFA's own header is kept with the
        // automaton, in the lines every call reads: `edge`, the classes)
        if from > 0 && nfa.only_at_zero {
            return false;
        }
        let len = buf.len();
        let w = self.fwd.w;
        let ncls = w - 2;
        // forward: the end of the leftmost-longest match
        if self.fwd.maybe_flush() {
            self.sv.epoch = 0;
        }
        let mut s;
        let mut p = from;
        let mut last = usize::MAX;
        // where the oldest group of the state started (a lower bound; exact
        // when gknown), and the same for the match that ends at `last`
        let mut gstart = from;
        let mut gknown = true;
        let mut mstart = from;
        let mut mknown = false;
        let mut tail_seen = false;
        #[cfg(feature = "prof")]
        let mut skipped = 0usize;
        let sv = &self.sv;
        if occ.grown && self.keep && sv.epoch == occ.epoch() && sv.from == from && sv.len <= len {
            // the same search on a buffer that has only grown: on from where it stood
            if sv.len == len || sv.s == 0 {
                return false;
            }
            s = sv.s as usize;
            p = sv.len;
            gstart = sv.gstart;
            gknown = sv.gknown;
            at = usize::MAX;
            if sv.s == self.fwd.idle {
                if let Some(l) = &self.fwd.lit {
                    p = std::cmp::max(from, p.saturating_sub(l.len() - 1));
                }
            }
        } else {
            let left = if from == 0 {
                self.fwd.edge
            } else if self.fwd.edge == CTX_OTHER {
                CTX_OTHER
            } else {
                nfa.ctx_of_cls[nfa.cls[buf[from - 1] as usize] as usize]
            };
            s = self.fwd.init(nfa, left) as usize;
        }
        'scan: loop {
            if s as u32 == self.fwd.idle {
                // no thread alive: skip to a byte that can start a match
                let rest = &buf[p..];
                if let Some(l) = &self.fwd.lit {
                    #[cfg(feature = "prof")]
                    unsafe {
                        PROF_SKIP[4].0 += 1;
                    }
                    // (the first byte by memchr, the rest compared here: the
                    // automaton's own rows stay cold on a miss; byte by byte, a
                    // call of memcmp for two or three bytes costs more than they do)
                    let k = l.len();
                    let mut q = 0;
                    let found = if at != usize::MAX {
                        // (the caller has found it; from == p.  The bytes
                        // of the literal are not read: one cache line less)
                        let i = at - p;
                        at = usize::MAX;
                        Some(i)
                    } else { let b0 = l[0]; loop {
                        match occ.next(b0, buf, p + q) {
                            Some(i) => {
                                q = i - p;
                                if rest.len() - q >= k && rest[q + 1] == l[1] && (k == 2 || rest[q + 2..q + k].iter().zip(&l[2..]).all(|(x, y)| x == y)) {
                                    break Some(q);
                                }
                                q += 1;
                            }
                            None => break None,
                        }
                    } };
                    match found {
                        Some(i) => {
                            gstart = p + i;
                            gknown = true;
                            p += i + k;
                            s = self.fwd.lit_state as usize;
                            if s as u32 == UNK {
                                s = self.fwd.make_lit_state(nfa) as usize;
                            }
                            #[cfg(feature = "prof")]
                            {
                                skipped += i + k;
                            }
                            // (the literal is not the whole of a match: the state is not idle)
                        }
                        None => {
                            #[cfg(feature = "prof")]
                            {
                                skipped += len - p;
                            }
                            p = len;
                        }
                    }
                } else {
                if let Skip::Unknown = self.fwd.skip {
                    self.fwd.make_skip(nfa);
                }
                let f = match self.fwd.skip {
                    Skip::One(a) => occ.next(a, buf, p).map(|i| i - p),
                    _ => self.fwd.skip.find(rest),
                };
                #[cfg(feature = "prof")]
                unsafe {
                    skipped += f.unwrap_or(len - p);
                    let k = match &self.fwd.skip { Skip::No | Skip::Unknown => 0, Skip::One(_) => 1, Skip::Two(..) => 2, Skip::Three(..) => 3, Skip::Table(_) => 4 };
                    PROF_SKIP[k].0 += 1;
                    PROF_SKIP[k].1 += f.unwrap_or(len - p) as u64;
                }
                match f {
                    Some(i) => p += i,
                    None => p = len,
                }
                gstart = p;
                gknown = true;
                }
            } else if self.fwd.waiting && self.fwd.init_cache.contains(&(s as u32)) {
                // no thread alive in a regex with assertions: skip the
                // bytes that start nothing after any byte, and stand in
                // the state that belongs to the last one skipped
                if let Skip::Unknown = self.fwd.skip {
                    self.fwd.make_skip_waiting(nfa);
                }
                let i = self.fwd.skip.find(&buf[p..]).unwrap_or(len - p);
                if i > 0 {
                    p += i;
                    s = self.fwd.init(nfa, nfa.ctx_of_cls[nfa.cls[buf[p - 1] as usize] as usize]) as usize;
                    #[cfg(feature = "prof")]
                    {
                        skipped += i;
                    }
                }
                gstart = p;
                gknown = true;
            }
            // the plain run: no match signalled, the next state alive
            let mut e;
            loop {
                let trans = &self.fwd.trans[..];
                let s0 = s;
                let stop = std::cmp::min(len, p + STRETCH);
                while p < stop {
                    e = trans[s + nfa.cls[buf[p] as usize] as usize];
                    if e > NEXT {
                        break;
                    }
                    #[cfg(feature = "prof")]
                    unsafe {
                        if e as usize == s {
                            PROF_SELF += 1;
                        } else {
                            prof_self();
                        }
                    }
                    s = e as usize;
                    p += 1;
                }
                if p < stop || p >= len {
                    break;
                }
                // a stretch, and the state where it was: if it stays on
                // bytes, the rest of the stay is a search for one that leaves
                if s == s0 {
                    let n = self.fwd.stay(nfa, s, 1, &buf[p..]);
                    if n > 0 {
                        p += n;
                        break;
                    }
                }
            }
            let c = if p < len { nfa.cls[buf[p] as usize] as usize } else { ncls };
            e = self.fwd.trans[s + c];
            if e == UNK {
                e = self.fwd.compute(nfa, (s / w) as u32, c);
            }
            if e & M != 0 {
                if mode == Mode::Bool {
                    return true;
                }
                last = p;
                if e & M_FRESH != 0 {
                    mstart = p;
                    mknown = true;
                } else {
                    mstart = gstart;
                    mknown = gknown && e & M_LOST == 0;
                }
            }
            if e & BORN != 0 {
                gstart = p;
                gknown = true;
            } else if e & SHIFT != 0 {
                gknown = false;
            }
            if p == len {
                break 'scan;
            }
            s = (e & NEXT) as usize;
            if s == 0 {
                break 'scan;
            }
            p += 1;
            if e & FLAGS == M | SPECIAL {
                if self.fwd.tail(s) {
                    // the oldest group matches whatever follows: to the end
                    if cfg!(debug_assertions) {
                        tail_seen = true;
                    } else {
                        last = len;
                        mstart = gstart;
                        mknown = gknown;
                        break 'scan;
                    }
                }
                // the run of matches: the oldest group matches before every byte
                let p0 = p;
                loop {
                    let trans = &self.fwd.trans[..];
                    let s0 = s;
                    let stop = std::cmp::min(len, p + STRETCH);
                    while p < stop {
                        let e2 = trans[s + nfa.cls[buf[p] as usize] as usize];
                        if e2 & FLAGS != M | SPECIAL || e2 & NEXT == 0 {
                            break;
                        }
                        #[cfg(feature = "prof")]
                        unsafe {
                            if (e2 & NEXT) as usize == s {
                                PROF_SELF += 1;
                            } else {
                                prof_self();
                            }
                        }
                        s = (e2 & NEXT) as usize;
                        p += 1;
                    }
                    if p < stop || p >= len {
                        break;
                    }
                    if s == s0 {
                        let n = self.fwd.stay(nfa, s, 3, &buf[p..]);
                        if n > 0 {
                            p += n;
                            break;
                        }
                    }
                }
                if p > p0 {
                    last = p - 1;
                    mstart = gstart;
                    mknown = gknown;
                }
            }
        }
        #[cfg(feature = "prof")]
        unsafe {
            let k = if last == usize::MAX { 0 } else { 1 } + if nfa.only_at_zero { 2 } else { 0 };
            prof_self();
            PROF_FWD[k].0 += 1;
            PROF_FWD[k].1 += (p - from - skipped) as u64;
            PROF_FWD[k].2 += skipped as u64;
        }
        debug_assert!(!tail_seen || (last == len && mstart == gstart && mknown == gknown), "tail: last {} len {} mstart {} gstart {} {} {}", last, len, mstart, gstart, mknown, gknown);
        let _ = tail_seen;
        if last == usize::MAX {
            if occ.grown && self.keep {
                self.sv = Saved { epoch: occ.epoch(), len, from, gstart, s: s as u32, gknown };
            }
            return false;
        }
        let end = last;
        // the start is known: the span needs no backward pass (debug builds
        // make it all the same, to check the knowledge)
        if mknown && mode == Mode::Span && !cfg!(debug_assertions) {
            regs.clear();
            regs.push((mstart as isize, end as isize));
            return true;
        }
        // the groups without the backward pass, where every fork on the way
        // is decided by the next byte
        #[cfg(feature = "prof")]
        if mode == Mode::Caps {
            self.wf[0] += 1;
            if !mknown { self.wf[5] += 1; } else if self.wait > 0 { self.wf[4] += 1; }
        }
        #[cfg(feature = "prof")]
        let t0 = unsafe { ticks() };
        if mknown && mode == Mode::Caps {
            if self.wait > 0 {
                self.wait -= 1;
            } else if self.walk_forward(buf, mstart, end, regs) {
                self.backoff = 0;
                #[cfg(feature = "prof")]
                { self.wf[1] += 1; self.wf[6] += unsafe { ticks() } - t0; }
                #[cfg(debug_assertions)]
                {
                    let mut r2 = Regs::new();
                    let st = self.back_scan(buf, from, end, true);
                    r2.push((st as isize, end as isize));
                    self.walk(st, end, &mut r2);
                    debug_assert!(*regs == r2, "forward walk {:?} sifted walk {:?}", regs, r2);
                }
                return true;
            } else {
                self.backoff = self.backoff.saturating_mul(2).saturating_add(1);
                self.wait = self.backoff;
            }
        }
        let lo = if cfg!(debug_assertions) { from } else { mstart };
        #[cfg(feature = "prof")]
        unsafe {
            if PROF_REP == 3 {
                // (the cost of a forward scan that matches: once more, for nothing)
                PROF_REP = 0;
                self.exec(buf, from, usize::MAX, Mode::Bool, &mut Regs::new(), occ);
                PROF_REP = 3;
            }
            if PROF_REP == 1 {
                self.back_scan(buf, lo, end, mode == Mode::Caps);
            }
        }
        let start = self.back_scan(buf, lo, end, mode == Mode::Caps);
        #[cfg(feature = "prof")]
        if mode == Mode::Caps { self.walk(start, end, &mut Regs::from([(start as isize, end as isize)])); self.wf[7] += unsafe { ticks() } - t0; }
        debug_assert!(start >= mstart && (!mknown || start == mstart), "start {} mstart {} known {}", start, mstart, mknown);
        regs.clear();
        regs.push((start as isize, end as isize));
        if mode == Mode::Caps {
            #[cfg(feature = "prof")]
            unsafe {
                if PROF_REP == 2 {
                    self.walk(start, end, regs);
                    regs.truncate(1);
                }
            }
            self.walk(start, end, regs);
        }
        true
    }

    /// Every place from `lo` on that a match begins at, whatever its end,
    /// one bit a place: one pass backward from the end of the buffer, of
    /// the automaton that begins a match at every place it comes by.
    #[inline(never)]
    fn starts_all(&mut self, buf: &[u8], lo: usize, bits: &mut Vec<u64>, ball: &mut Option<Box<Back>>) {
        if self.nfa.preds_eps.is_empty() {
            self.nfa.make_preds();
        }
        let nfa = &self.nfa;
        let back = ball.get_or_insert_with(|| {
            let mut b = Back::new(nfa);
            b.all = true;
            Box::new(b)
        });
        back.maybe_flush();
        let ncls = nfa.ncls;
        let w = back.w;
        bits.clear();
        bits.resize(buf.len() / 64 + 1, 0);
        let mut s = back.init(nfa.edge()) as usize;
        let mut p = buf.len();
        let mut acc = 0u64;
        loop {
            let c = if p > 0 { nfa.cls[buf[p - 1] as usize] as usize } else { ncls };
            let i = s * w + c;
            let mut e = back.trans[i];
            if e == UNK {
                e = back.compute(nfa, s as u32, c);
            }
            acc |= ((e & 1) as u64) << (p % 64);
            if p % 64 == 0 || p == lo {
                bits[p / 64] = acc;
                acc = 0;
                if p == lo {
                    break;
                }
            }
            s = (e >> 1) as usize;
            p -= 1;
        }
    }

    /// The backward pass from the end of the match down to `lo`: the start
    /// of the match and, for the walk, the sifted set of every position.
    #[inline]
    fn back_scan(&mut self, buf: &[u8], lo: usize, end: usize, caps: bool) -> usize {
        if self.nfa.preds_eps.is_empty() {
            self.nfa.make_preds();
        }
        let nfa = &self.nfa;
        let ncls = nfa.ncls;
        self.back.maybe_flush();
        let right = if end == buf.len() { nfa.edge() } else { nfa.ctx_of_cls[nfa.cls[buf[end] as usize] as usize] };
        let mut s = self.back.init(right);
        let w = self.back.w;
        self.posbuf.clear();
        let mut p = end;
        let mut start = usize::MAX;
        loop {
            let c = if p > 0 { nfa.cls[buf[p - 1] as usize] as usize } else { ncls };
            let i = s as usize * w + c;
            let mut e = self.back.trans[i];
            if e == UNK {
                e = self.back.compute(nfa, s, c);
            }
            if caps {
                self.posbuf.push(self.back.cid[i]);
            }
            if e & 1 != 0 {
                start = p;
            }
            if p == lo {
                break;
            }
            s = e >> 1;
            if s == 0 {
                break;
            }
            p -= 1;
        }
        debug_assert!(start != usize::MAX);
        #[cfg(feature = "prof")]
        unsafe {
            PROF_BACK[caps as usize].0 += 1;
            PROF_BACK[caps as usize].1 += (end - p) as u64;
            PROF_BACK[caps as usize].2 += (end - start) as u64;
        }
        start
    }

    /// The groups by a walk from the start alone: the first path in
    /// priority order that ends where the match ends, which is the path the
    /// sifted sets give.  A way that cannot take the next byte is no way; a
    /// loop over one set of bytes runs to the first byte outside the set (by
    /// a search) and is left there, or at the last place before it where
    /// what follows can take the byte.  Where two ways can both go on, the
    /// first is tried and the other remembered (`wstack`: a way out and the
    /// places it may be taken at, the highest first; `wtrail`: what the
    /// registers were).  false: an assertion stands at a fork, or coming
    /// back cost more than the backward pass would have: nothing is known.
    fn walk_forward(&mut self, buf: &[u8], start: usize, end: usize, regs: &mut Regs) -> bool {
        if self.first.is_empty() {
            self.first = firsts(&self.nfa);
            self.minlen = minlens(&self.nfa);
            self.leave = leaves(&self.nfa, &self.first, &self.minlen);
        }
        let nfa = &self.nfa;
        let first = &self.first[..];
        let leave = &self.leave[..];
        let (prev, stack, trail) = (&mut self.prev, &mut self.wstack, &mut self.wtrail);
        let n = self.nsub + 1;
        regs.clear();
        regs.push((start as isize, end as isize));
        regs.resize(n, (-1, -1));
        if nfa.has_opt {
            prev.clear();
            prev.extend_from_slice(regs);
        }
        let has = |s: &parse::Set, c: u8| s[(c >> 6) as usize] >> (c & 63) & 1 != 0;
        stack.clear();
        trail.clear();
        let budget = 8 * (end - start) + 256;
        let mut steps = 0usize;
        let mut node = nfa.start;
        let mut p = start;
        // (an arm that gets on goes round again; one that falls out of the
        // `match` has failed, and the walk comes back to the last way not taken)
        'walk: loop {
            match nfa.st[node as usize] {
                St::Match => {
                    if p == end {
                        return true;
                    }
                }
                St::Byte(set, nx) => {
                    // (with nothing to come back to, the byte is the one the match took)
                    if stack.is_empty() || (p < end && has(&nfa.sets[set as usize], buf[p])) {
                        p += 1;
                        node = nx;
                        continue 'walk;
                    }
                }
                St::Eps(nx) => {
                    node = nx;
                    continue 'walk;
                }
                St::Assert(a, nx) => {
                    node = nx;
                    if stack.is_empty() {
                        continue 'walk;
                    }
                    let l = if p == 0 { CTX_EDGE } else { byte_ctx(buf[p - 1]) };
                    let r = if p == buf.len() { CTX_EDGE } else { byte_ctx(buf[p]) };
                    if assert_ok(a, l, r, nfa.multiline) {
                        continue 'walk;
                    }
                }
                St::Split(a, b) => {
                    let lv = leave[node as usize];
                    if lv.kind == LV_ASSERT {
                        return false;
                    }
                    let (fa, fb) = (&first[a as usize], &first[b as usize]);
                    if lv.kind != LV_NONE {
                        // x*: to the first byte outside x
                        let rest = &buf[p..end];
                        let q = p + match lv.kind {
                            LV_ALL => rest.len(),
                            LV_ONE => find::first::<1>([lv.b[0]; 3], rest).unwrap_or(rest.len()),
                            LV_TWO => find::first::<2>([lv.b[0], lv.b[1], 0], rest).unwrap_or(rest.len()),
                            LV_THREE => find::first::<3>([lv.b[0], lv.b[1], lv.b[2]], rest).unwrap_or(rest.len()),
                            _ => {
                                let set = &fa.0;
                                rest.iter().position(|&c| !has(set, c)).unwrap_or(rest.len())
                            }
                        };
                        if !lv.overlap || q == p {
                            // (with nothing to come back to, the way out is the one the match took)
                            if stack.is_empty() || if q == end { fb.1 & F_MATCH != 0 } else { has(&fb.0, buf[q]) } {
                                p = q;
                                node = b;
                                continue 'walk;
                            }
                        } else {
                            // what follows the loop can take bytes of x: the
                            // loop may have to be left before q, and is not
                            // left nearer the end of the match than the
                            // shortest way from there to the end of the regex
                            let cap = end - std::cmp::min(lv.min_out as usize, end);
                            if cap >= q {
                                stack.push(Frame { node: b, mark: trail.len() as u32, lo: p, hi: q });
                                if if q == end { fb.1 & F_MATCH != 0 } else { has(&fb.0, buf[q]) } {
                                    p = q;
                                    node = b;
                                    continue 'walk;
                                }
                            } else if cap >= p {
                                stack.push(Frame { node: b, mark: trail.len() as u32, lo: p, hi: cap + 1 });
                            }
                        }
                    } else if p < end {
                        let c = buf[p];
                        if has(&fa.0, c) {
                            node = a;
                            if has(&fb.0, c) {
                                let left = (end - p) as u32;
                                if left < self.minlen[a as usize] {
                                    node = b;
                                } else if left >= self.minlen[b as usize] {
                                    steps += 1;
                                    if steps > budget {
                                        return false;
                                    }
                                    stack.push(Frame { node: b, mark: trail.len() as u32, lo: p, hi: p + 1 });
                                }
                            }
                            continue 'walk;
                        } else if has(&fb.0, c) {
                            node = b;
                            continue 'walk;
                        }
                    } else if fa.1 & F_MATCH != 0 {
                        node = a;
                        continue 'walk;
                    } else if fb.1 & F_MATCH != 0 {
                        node = b;
                        continue 'walk;
                    }
                }
                St::Open(g, nx) => {
                    let g = g as usize + 1;
                    if !stack.is_empty() {
                        trail.push((g as u32, regs[g]));
                    }
                    regs[g] = (p as isize, -1);
                    node = nx;
                    continue 'walk;
                }
                St::Close(g, opt, nx) => {
                    let g = g as usize + 1;
                    if !stack.is_empty() {
                        if nfa.has_opt {
                            for i in 0..n {
                                trail.push((i as u32, regs[i]));
                                trail.push(((n + i) as u32, prev[i]));
                            }
                        } else {
                            trail.push((g as u32, regs[g]));
                        }
                    }
                    close_reg(regs, prev, g, p as isize, opt, nfa.has_opt);
                    node = nx;
                    continue 'walk;
                }
                St::Backref(..) => unreachable!(),
            }
            // back to the last way not taken, at its highest place left
            loop {
                let f = match stack.last_mut() {
                    Some(f) => f,
                    None => {
                        debug_assert!(false, "the walk found no path");
                        return false;
                    }
                };
                let fs = &first[f.node as usize].0;
                let mut r = f.hi;
                let mut found = false;
                while r > f.lo {
                    r -= 1;
                    if has(fs, buf[r]) {
                        found = true;
                        break;
                    }
                }
                steps += 1 + f.hi - r;
                if steps > budget {
                    return false;
                }
                while trail.len() > f.mark as usize {
                    let (i, v) = trail.pop().unwrap();
                    if (i as usize) < n {
                        regs[i as usize] = v;
                    } else {
                        prev[i as usize - n] = v;
                    }
                }
                if found {
                    node = f.node;
                    p = r;
                    if r == f.lo {
                        stack.pop();
                    } else {
                        f.hi = r;
                    }
                    break;
                }
                stack.pop();
            }
        }
    }

    /// The groups: the first path in priority order over the sifted sets.
    #[inline]
    fn walk(&mut self, start: usize, end: usize, regs: &mut Regs) {
        let nfa = &self.nfa;
        regs.resize(self.nsub + 1, (-1, -1));
        self.prev.clear();
        self.prev.extend_from_slice(regs);
        let mut node = nfa.start;
        let mut p = start;
        loop {
            #[cfg(feature = "prof")]
            unsafe {
                PROF_WALK += 1;
            }
            match nfa.st[node as usize] {
                St::Match => break,
                St::Byte(_, nx) => {
                    p += 1;
                    node = nx;
                }
                St::Eps(nx) | St::Assert(_, nx) => node = nx,
                St::Split(a, b) => {
                    let cl = &self.back.closures[self.posbuf[end - p] as usize];
                    node = if cl[a as usize / 64] >> (a % 64) & 1 != 0 { a } else { b };
                }
                St::Open(g, nx) => {
                    regs[g as usize + 1] = (p as isize, -1);
                    node = nx;
                }
                St::Close(g, opt, nx) => {
                    close_reg(regs, &mut self.prev, g as usize + 1, p as isize, opt, nfa.has_opt);
                    node = nx;
                }
                St::Backref(..) => unreachable!(),
            }
        }
    }

    #[inline(never)]
    fn exec_bt(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ) -> bool {
        // first without the memo (most searches are short, and taking it
        // up costs a thousand steps), for as many steps as there are nodes
        // of the regex at places of the buffer: a search that has made
        // more has stood at one of them twice, or its registers have
        // changed.  Beyond that the same search goes on with the memo,
        // which keeps it polynomial.  The memo only skips paths that
        // cannot change the answer.
        let budget = (self.nfa.st.len() as u64).saturating_mul((buf.len() - from + 1) as u64).saturating_mul(BT_ALONE.0) / BT_ALONE.1 + 1024;
        // debug builds, SEDES_BT_MEMO set: the search with the memory from
        // the first step, and its answer compared with the search that
        // takes it up on the way (SEDES_BT_MEMO=N: after N steps, and
        // after one more with every search, so that it is taken up at
        // every kind of place)
        #[cfg(debug_assertions)]
        {
            static FORCE: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
            static TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            if let Some(n) = *FORCE.get_or_init(|| std::env::var("SEDES_BT_MEMO").ok().map(|v| v.parse().unwrap_or(u64::MAX))) {
                let budget = if n == u64::MAX { budget } else { n + TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 61 };
                let mut r2 = regs.clone();
                let a = self.run_bt(buf, from, mode, &mut r2, occ, 0);
                let b = self.run_bt(buf, from, mode, regs, occ, budget);
                assert_eq!(a, b, "the memo changed the answer");
                if a && mode != Mode::Bool {
                    let k = if mode == Mode::Span { 1 } else { r2.len() };
                    assert_eq!(r2[..k], regs[..k], "the memo changed the registers");
                }
                return b;
            }
        }
        self.run_bt(buf, from, mode, regs, occ, budget)
    }

    /// `run_bt` for a regex that matches at the start of the buffer or
    /// nowhere, asked there.  Its twin is needed for no place: it is asked
    /// for a no and for the longest end, and while it gives neither, calls
    /// are made without it (see `tw_wait`).
    #[inline(never)]
    fn run_bt_zero(&mut self, buf: &[u8], mode: Mode, regs: &mut Regs, occ: &mut Occ, budget: u64) -> bool {
        let n = self.nsub + 1;
        let alone = bts(&mut self.bt).tw_wait > 0;
        let bound;
        if alone {
            bts(&mut self.bt).tw_wait -= 1;
            bound = buf.len() as isize;
        } else {
            if !self.relaxed.as_mut().unwrap().exec(buf, 0, usize::MAX, Mode::Span, regs, occ) {
                let st = bts(&mut self.bt);
                st.tw_streak = 0;
                st.tw_backoff = 0;
                return false;
            }
            debug_assert!(regs[0].0 == 0);
            bound = regs[0].1;
        }
        let st = bts(&mut self.bt);
        st.trail.clear();
        st.trail_id.clear();
        st.trail_g.clear();
        if st.first.is_empty() {
            bt_tables(&self.nfa, st);
        }
        st.ahead.clear();
        st.far.clear();
        st.far_from = usize::MAX;
        let mut bt = Bt { nfa: &self.nfa, buf, n, id: BT_NO_ID, best_end: -1, bound, bool_mode: mode == Mode::Bool, done: false, memo: false, steps: budget, st };
        bt.dfs(self.nfa.start, 0);
        let (best_end, done, memo, used) = (bt.best_end, bt.done, bt.memo, budget.saturating_sub(bt.steps));
        let st = bts(&mut self.bt);
        if alone {
            // (debug builds: the twin has a match wherever this regex has one, and none ends later)
            #[cfg(debug_assertions)]
            {
                let mut r2 = Regs::new();
                let t = self.relaxed.as_mut().unwrap().exec(buf, 0, usize::MAX, Mode::Span, &mut r2, occ);
                assert!(t || !(best_end >= 0 || done), "a match without the twin's");
                assert!(!t || best_end <= r2[0].1, "a match longer than the twin's");
            }
            // what the search cost, against the twin's pass over the buffer
            if memo || used.saturating_mul(BT_STEP as u64) > buf.len() as u64 + BT_TWIN {
                st.tw_need = st.tw_need.saturating_mul(2).saturating_add(1);
                st.tw_streak = 0;
                st.tw_backoff = 0;
                st.tw_wait = 0;
            }
        } else if best_end == bound && bound < buf.len() as isize {
            // (an end the twin gave that the search alone would not have
            // stopped at: a match that ends the buffer is the longest
            // there can be either way)
            st.tw_streak = 0;
            st.tw_backoff = 0;
        } else {
            st.tw_streak = st.tw_streak.saturating_add(1);
            if st.tw_streak > st.tw_need {
                st.tw_backoff = st.tw_backoff.saturating_mul(2).saturating_add(1);
                st.tw_wait = st.tw_backoff;
            }
        }
        if best_end >= 0 {
            regs.clear();
            regs.extend_from_slice(&st.best);
            regs[0] = (0, best_end);
            return true;
        }
        done
    }

    /// `budget`: the steps before the memory is taken up
    fn run_bt(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ, budget: u64) -> bool {
        let n = self.nsub + 1;
        {
            let st = bts(&mut self.bt);
            // (the room of the memory, should it be taken up: see BT_ROOM)
            st.room0 = buf.len() - from + 1;
            // (whether a loop can be left is asked at the first fork of
            // every search: what the last one learned was of other bytes)
            st.lv_wait = 0;
            st.lv_backoff = 0;
            st.regs.clear();
            st.regs.resize(n, (-1, -1));
            st.prev.clear();
            st.prev.resize(n, (-1, -1));
            // (what `recurs` knows is of the buffer of one call)
            if st.z_at != usize::MAX {
                st.z_at = usize::MAX;
                st.zs.clear();
            }
        }
        if self.nfa.only_at_zero && from == 0 {
            return self.run_bt_zero(buf, mode, regs, occ, budget);
        }
        let mut steps = budget;
        let mut memo = false;
        let mut from = from;
        if let Some(fr) = &self.far {
            if fr.rep.is_some() || (fr.cand_lo <= from && fr.cand_key == (occ.epoch(), buf.as_ptr() as usize, buf.len())) {
                return self.run_bt_far(buf, from, mode, regs, occ, steps, memo);
            }
        }
        // (the searches that may fail before `twin_limit` is asked, and
        // how many of them are left: none fewer than BT_PASS come to a pass)
        let mut limit = BT_PASS;
        let mut left = limit;
        loop {
            // The twin without back-references matches wherever this regex
            // does: no match there, no match here; no match here starts
            // before the leftmost match there, or ends after the longest
            // match there from the same start.
            let rel = self.relaxed.as_mut().unwrap();
            if !rel.exec(buf, from, usize::MAX, Mode::Span, regs, occ) {
                return false;
            }
            let p = regs[0].0 as usize;
            let bound = regs[0].1;
            // (the registers are as `run_bt` set them: a search that
            // finds nothing puts them back, see `rewind`)
            let st = bts(&mut self.bt);
            st.trail.clear();
            st.trail_id.clear();
            st.trail_g.clear();
            if st.first.is_empty() {
                bt_tables(&self.nfa, st);
            }
            st.ahead.clear();
            st.far.clear();
            st.far_from = usize::MAX;
            let mut bt = Bt { nfa: &self.nfa, buf, n, id: BT_NO_ID, best_end: -1, bound, bool_mode: mode == Mode::Bool, done: false, memo, steps, st };
            bt.dfs(self.nfa.start, p);
            steps = bt.steps;
            memo = bt.memo;
            if bt.best_end < 0 && !bt.done {
                bt.rewind();
            }
            if bt.best_end >= 0 {
                let e = bt.best_end;
                regs.clear();
                regs.extend_from_slice(&bts(&mut self.bt).best);
                regs[0] = (p as isize, e);
                return true;
            }
            if bt.done {
                return true;
            }
            if p == buf.len() || self.nfa.only_at_zero {
                return false;
            }
            from = p + 1;
            // Asked for a start again and again on one buffer, the twin
            // has cost more than one pass backward, and that pass tells
            // every place a match of the twin begins at: on with those
            // (`run_bt_far`).
            left -= 1;
            if left == 0 {
                limit = self.twin_limit(buf, from, occ, limit);
                if limit == 0 {
                    return self.run_bt_far(buf, from, mode, regs, occ, steps, memo);
                }
                left = limit;
            }
        }
    }

    /// The calls of the twin on this buffer still to go before the pass
    /// for all starts is made (see BT_PASS; a call counted as BT_TWIN, its
    /// bytes as nothing), `since` more of them made by now; none to go:
    /// the pass is due.
    #[cold]
    #[inline(never)]
    fn twin_limit(&mut self, buf: &[u8], from: usize, occ: &Occ, since: u64) -> u64 {
        let key = (occ.epoch(), buf.as_ptr() as usize, buf.len());
        let calls = BT_PASS * ((buf.len() - from) as u64 * BT_STEP as u64 + BT_TWIN) / BT_TWIN;
        let st = self.far.get_or_insert_with(|| Box::new(Far { cand_lo: usize::MAX, ..Far::default() }));
        let had = if st.tw_key == key { st.tw_spent / BT_TWIN } else { 0 } + since;
        st.tw_key = key;
        st.tw_spent = if had >= calls { u64::MAX } else { had * BT_TWIN };
        calls.saturating_sub(had)
    }

    /// The search of `run_bt` from `from` on, for a regex or a buffer of
    /// which more is known than the twin tells: the bytes a match must
    /// have twice (`rep`), the places the twin's matches begin at (`cand`).
    #[inline(never)]
    fn run_bt_far(&mut self, buf: &[u8], from: usize, mode: Mode, regs: &mut Regs, occ: &mut Occ, steps: u64, memo: bool) -> bool {
        let n = self.nsub + 1;
        let key = (occ.epoch(), buf.as_ptr() as usize, buf.len());
        let mut steps = steps;
        let mut memo = memo;
        let mut from = from;
        let mut have = {
            let fr = self.far.as_ref().unwrap();
            fr.cand_key == key && from >= fr.cand_lo
        };
        let rep = self.far.as_ref().unwrap().rep;
        loop {
            // A back-reference at a fixed distance from its group of a
            // fixed length: every match has those bytes twice at that
            // distance.  No such place, no match; and where the bytes
            // before the group are of a fixed length too, no match
            // begins before the first such place allows.
            if let Some((k0, d, l)) = rep {
                let lo = from + if k0 == u32::MAX { 0 } else { k0 as usize };
                match find_repeat(buf, lo, d as usize, l as usize) {
                    None => {
                        // (debug builds: the search without this finds nothing)
                        #[cfg(debug_assertions)]
                        {
                            let keep = self.far.as_mut().unwrap().rep.take();
                            let r = self.run_bt(buf, from, mode, regs, occ, steps);
                            self.far.as_mut().unwrap().rep = keep;
                            assert!(!r, "a match without the bytes twice");
                        }
                        return false;
                    }
                    Some(i) => {
                        if k0 != u32::MAX {
                            from = i - k0 as usize;
                        }
                    }
                }
            }
            // The pass, once the twin's calls for a start have come to
            // what it costs (see BT_PASS): from then on the start is the
            // next place it tells, and the twin is asked for the longest
            // end only, while searches with it cost less (see `Two`).
            let fr = self.far.as_mut().unwrap();
            if !have && fr.tw_key == key && fr.tw_spent >= BT_PASS * ((buf.len() - from) as u64 * BT_STEP as u64 + BT_TWIN) {
                self.relaxed.as_mut().unwrap().starts_all(buf, from, &mut fr.cand, &mut fr.ball);
                fr.cand_key = key;
                fr.cand_lo = from;
                have = true;
            }
            // A place to search from without the twin: the next the pass
            // tells, or where the bytes stand twice.
            let known = matches!(rep, Some((k0, _, _)) if k0 != u32::MAX);
            let mut p = from;
            if have {
                p = match next_bit(&fr.cand, from, buf.len()) {
                    Some(p) => p,
                    None => {
                        #[cfg(debug_assertions)]
                        assert!(!self.relaxed.as_mut().unwrap().exec(buf, from, usize::MAX, Mode::Span, regs, occ), "a start of the twin not told");
                        return false;
                    }
                };
                #[cfg(debug_assertions)]
                {
                    let t = self.relaxed.as_mut().unwrap().exec(buf, from, usize::MAX, Mode::Span, regs, occ);
                    assert!(t && regs[0].0 as usize == p, "another start of the twin");
                }
                if p > from && known {
                    // (a later start: the bytes are asked for again from there)
                    from = p;
                    continue;
                }
            }
            let (bound, alone);
            if have || known {
                // With the twin or without it, as searches have cost
                // less so far (see `Two`).
                alone = self.far.as_ref().unwrap().two.alone();
                if alone {
                    bound = buf.len() as isize;
                } else {
                    let t = self.relaxed.as_mut().unwrap().exec(buf, p, usize::MAX, Mode::Span, regs, occ);
                    debug_assert!(!have || (t && regs[0].0 as usize == p));
                    if !t || regs[0].0 as usize != p {
                        // no match from here on, or none before a later
                        // place: what the twin is asked for, and all it cost
                        let q = if t { regs[0].0 as usize } else { buf.len() };
                        self.far.as_mut().unwrap().two.paid(false, BT_TWIN / BT_STEP as u64 + (q - p) as u64 / 4);
                        if !t {
                            return false;
                        }
                        from = q;
                        continue;
                    }
                    bound = regs[0].1;
                }
            } else {
                let rel = self.relaxed.as_mut().unwrap();
                if !rel.exec(buf, from, usize::MAX, Mode::Span, regs, occ) {
                    return false;
                }
                p = regs[0].0 as usize;
                bound = regs[0].1;
                alone = false;
                let st = self.far.as_mut().unwrap();
                if st.tw_key != key {
                    st.tw_key = key;
                    st.tw_spent = 0;
                }
                st.tw_spent = st.tw_spent.saturating_add((bound as usize - from) as u64 * (BT_STEP as u64 / 4) + BT_TWIN);
            }
            // (the registers are as `run_bt` set them: a search that
            // finds nothing puts them back, see `rewind`)
            let st = bts(&mut self.bt);
            st.trail.clear();
            st.trail_id.clear();
            st.trail_g.clear();
            if st.first.is_empty() {
                bt_tables(&self.nfa, st);
            }
            st.ahead.clear();
            st.far.clear();
            st.far_from = usize::MAX;
            let mut bt = Bt { nfa: &self.nfa, buf, n, id: BT_NO_ID, best_end: -1, bound, bool_mode: mode == Mode::Bool, done: false, memo, steps, st };
            bt.dfs(self.nfa.start, p);
            let used = steps.saturating_sub(bt.steps);
            steps = bt.steps;
            memo = bt.memo;
            if bt.best_end < 0 && !bt.done {
                bt.rewind();
            }
            if alone {
                // (debug builds: the twin has a match wherever this regex has one, and none ends later)
                #[cfg(debug_assertions)]
                if bt.best_end >= 0 || bt.done {
                    let mut r2 = Regs::new();
                    let t = self.relaxed.as_mut().unwrap().exec(buf, p, usize::MAX, Mode::Span, &mut r2, occ);
                    assert!(t && r2[0].0 as usize == p, "a match without the twin's");
                    assert!(bt.done || bt.best_end <= r2[0].1, "a match longer than the twin's");
                }
            }
            if have || known {
                // what the search cost, and the twin's call if it was asked
                let cost = used.saturating_add(if alone { 0 } else { BT_TWIN / BT_STEP as u64 + (bound as usize - p) as u64 / 4 });
                self.far.as_mut().unwrap().two.paid(alone, cost);
            }
            if bt.best_end >= 0 {
                let e = bt.best_end;
                regs.clear();
                regs.extend_from_slice(&bts(&mut self.bt).best);
                regs[0] = (p as isize, e);
                return true;
            }
            if bt.done {
                return true;
            }
            if p == buf.len() || self.nfa.only_at_zero {
                return false;
            }
            from = p + 1;
        }
    }
}

/// The ends of groups whose text must stand again further on (see
/// `Bt::recurs`): the end of group g, where no way from it comes to the
/// end of the regex without a back-reference to g (with gnulib's rules the
/// group then has this text there: a group in a repetition, or one a path
/// can go round, is refused), and where the way to that back-reference
/// has a fork (else the search comes to it in a few steps by itself).
/// The value is the fewest bytes between the end and the back-reference,
/// with AGAIN_END where there is one back-reference to g and every way on
/// from it comes to the end of the buffer (`$` without M, `\'`) before a
/// byte: the text of the group must then end the buffer.
fn bt_again(nfa: &Nfa) -> Vec<u32> {
    let n = nfa.st.len();
    let mut out = vec![u32::MAX; n];
    if nfa.icase {
        return out;
    }
    let mut seen = vec![u32::MAX; n];
    let mut stack = Vec::new();
    let mut dist = vec![u32::MAX; n];
    let mut dq = std::collections::VecDeque::new();
    for (i, st) in nfa.st.iter().enumerate() {
        let (g, nx) = match *st {
            St::Close(g, _, nx) => (g, nx),
            _ => continue,
        };
        if !nfa.st.iter().any(|x| matches!(*x, St::Backref(h, _) if h == g)) {
            continue;
        }
        // every way to the end passes a back-reference to g; one has a fork
        let mut fork = false;
        let mut ends = false;
        stack.clear();
        stack.push(nx);
        while let Some(x) = stack.pop() {
            if seen[x as usize] == i as u32 {
                continue;
            }
            seen[x as usize] = i as u32;
            match nfa.st[x as usize] {
                St::Backref(h, _) if h == g => {}
                St::Match => ends = true,
                St::Split(a, b) => {
                    fork = true;
                    stack.push(a);
                    stack.push(b);
                }
                St::Eps(nx) | St::Open(_, nx) | St::Close(_, _, nx) | St::Byte(_, nx) | St::Assert(_, nx) | St::Backref(_, nx) => stack.push(nx),
            }
        }
        if ends || !fork {
            continue;
        }
        // the fewest bytes to a back-reference to g (a byte counts one,
        // all else nothing)
        dist.iter_mut().for_each(|d| *d = u32::MAX);
        dq.clear();
        dist[nx as usize] = 0;
        dq.push_back(nx);
        let mut best = u32::MAX;
        while let Some(x) = dq.pop_front() {
            let d = dist[x as usize];
            let mut go = |y: u32, w: u32, dq: &mut std::collections::VecDeque<u32>| {
                if d + w < dist[y as usize] {
                    dist[y as usize] = d + w;
                    if w == 0 { dq.push_front(y) } else { dq.push_back(y) }
                }
            };
            match nfa.st[x as usize] {
                St::Backref(h, _) if h == g => best = std::cmp::min(best, d),
                St::Match => {}
                St::Split(a, b) => {
                    go(a, 0, &mut dq);
                    go(b, 0, &mut dq);
                }
                St::Byte(_, nx) => go(nx, 1, &mut dq),
                St::Eps(nx) | St::Open(_, nx) | St::Close(_, _, nx) | St::Assert(_, nx) | St::Backref(_, nx) => go(nx, 0, &mut dq),
            }
        }
        out[i] = std::cmp::min(best, AGAIN_END - 1);
        let refs: Vec<usize> = nfa.st.iter().enumerate().filter(|(_, x)| matches!(**x, St::Backref(h, _) if h == g)).map(|(j, _)| j).collect();
        if let [r] = refs[..] {
            let St::Backref(_, rn) = nfa.st[r] else { unreachable!() };
            let mut end = true;
            let mut been = vec![false; n];
            stack.clear();
            stack.push(rn);
            while let Some(x) = stack.pop() {
                if std::mem::replace(&mut been[x as usize], true) {
                    continue;
                }
                match nfa.st[x as usize] {
                    St::Assert(parse::Assert::Eol, _) if !nfa.multiline => {}
                    St::Assert(parse::Assert::BufLast, _) => {}
                    St::Split(a, b) => {
                        stack.push(a);
                        stack.push(b);
                    }
                    St::Eps(nx) | St::Open(_, nx) | St::Close(_, _, nx) | St::Assert(_, nx) => stack.push(nx),
                    St::Byte(..) | St::Backref(..) | St::Match => {
                        end = false;
                        break;
                    }
                }
            }
            if end {
                out[i] |= AGAIN_END;
            }
        }
    }
    out
}

/// In `BtState::again`: the back-reference must end the buffer.
const AGAIN_END: u32 = 1 << 31;

/// The questions of `recurs` from one start before the pass that answers
/// them is made (measured at 2, 4 and 8 too: each later pass loses)
const Z_ASKED: u32 = 1;

/// For every place i of `t`: the longest prefix of `t` that begins at i or
/// later (the Z-function, then its maximum from the right; at 0 the whole).
fn z_max(t: &[u8], out: &mut Vec<u32>, raw: Option<&mut Vec<u32>>) {
    let n = t.len();
    out.clear();
    out.resize(n + 1, 0);
    if n == 0 {
        if let Some(raw) = raw {
            raw.clear();
            raw.push(0);
        }
        return;
    }
    out[0] = n as u32;
    let (mut l, mut r) = (0usize, 0usize);
    for i in 1..n {
        let mut k = if i < r { std::cmp::min(r - i, out[i - l] as usize) } else { 0 };
        while i + k < n && t[k] == t[i + k] {
            k += 1;
        }
        out[i] = k as u32;
        if i + k > r {
            l = i;
            r = i + k;
        }
    }
    if let Some(raw) = raw {
        raw.clear();
        raw.extend_from_slice(out);
    }
    for i in (1..n).rev() {
        out[i] = std::cmp::max(out[i], out[i + 1]);
    }
}

/// What a search reads of the regex, made at the first search: the first
/// bytes of every node, the loops over one set, the groups of the key.
#[cold]
fn bt_tables(nfa: &Nfa, st: &mut BtState) {
    st.first = firsts(nfa);
    st.loops = bt_loops(nfa, &st.first);
    (st.key_mask, st.track) = bt_key(nfa);
    st.heads = bt_heads(nfa);
    // (where an empty round of an optional group puts the registers back,
    // a group's text can change on the way: not asked)
    st.again = if st.track { vec![u32::MAX; nfa.st.len()] } else { bt_again(nfa) };
    st.again_end = st.again.iter().any(|&a| a != u32::MAX && a & AGAIN_END != 0);
    for (i, (l, h)) in st.loops.iter_mut().zip(st.heads.iter()).enumerate() {
        l.head = *h != u64::MAX && !st.track && l.rkind == LV_NONE;
        if let (true, St::Split(_, b)) = (l.rkind != LV_NONE, nfa.st[i]) {
            (l.nk, l.nb) = match bt_fixed(nfa, b, st.track) {
                None => (NK_ASK, 0),
                Some(v) if v.is_empty() => (NK_NONE, 0),
                Some(v) if v.len() == 1 => (NK_ONE, v[0]),
                Some(_) => (NK_MORE, 0),
            };
        }
    }
}

/// reached without taking a byte: the end of the regex, an assertion, a back-reference
const F_MATCH: u8 = 1;
const F_ASSERT: u8 = 2;
const F_BACKREF: u8 = 4;

fn firsts(nfa: &Nfa) -> Vec<(parse::Set, u8)> {
    let n = nfa.st.len();
    let mut out = vec![([0u64; 4], 0u8); n];
    let mut seen = vec![u32::MAX; n];
    let mut stack = Vec::new();
    for i in 0..n {
        let mut f = ([0u64; 4], 0u8);
        stack.clear();
        stack.push(i as u32);
        while let Some(x) = stack.pop() {
            if seen[x as usize] == i as u32 {
                continue;
            }
            seen[x as usize] = i as u32;
            match nfa.st[x as usize] {
                St::Byte(set, _) => {
                    for (a, b) in f.0.iter_mut().zip(nfa.sets[set as usize].iter()) {
                        *a |= *b;
                    }
                }
                St::Eps(nx) | St::Open(_, nx) | St::Close(_, _, nx) => stack.push(nx),
                St::Split(a, b) => {
                    stack.push(a);
                    stack.push(b);
                }
                St::Assert(..) => f.1 |= F_ASSERT,
                St::Backref(..) => f.1 |= F_BACKREF,
                St::Match => f.1 |= F_MATCH,
            }
        }
        out[i] = f;
    }
    out
}

/// A way of the forward walk not taken yet: `node` from one of the places
/// lo..hi (the highest first) where it can take the byte, with the
/// registers as they were at `mark` of the trail.
struct Frame {
    node: u32,
    mark: u32,
    lo: usize,
    hi: usize,
}

/// Of a fork that is a loop over one set of bytes: how the first byte
/// outside the set is found, and whether what follows the loop can take a
/// byte of the set (then the loop may have to be left before its end).
#[derive(Clone, Copy)]
struct Leave {
    kind: u8,
    overlap: bool,
    b: [u8; 3],
    /// the shortest way from the loop's way out to the end of the regex
    min_out: u32,
}
const LV_NONE: u8 = 0;
const LV_ALL: u8 = 1;
const LV_ONE: u8 = 2;
const LV_TWO: u8 = 3;
const LV_THREE: u8 = 4;
const LV_SET: u8 = 5;
/// an assertion stands at the fork: the walk gives up
const LV_ASSERT: u8 = 6;

fn minlens(nfa: &Nfa) -> Vec<u32> {
    const FAR: u32 = u32::MAX / 2;
    let mut m = vec![FAR; nfa.st.len()];
    loop {
        let mut changed = false;
        for (i, s) in nfa.st.iter().enumerate() {
            let v = match *s {
                St::Match => 0,
                St::Byte(_, nx) => std::cmp::min(FAR, m[nx as usize] + 1),
                St::Split(a, b) => std::cmp::min(m[a as usize], m[b as usize]),
                St::Eps(nx) | St::Assert(_, nx) | St::Open(_, nx) | St::Close(_, _, nx) | St::Backref(_, nx) => m[nx as usize],
            };
            if v < m[i] {
                m[i] = v;
                changed = true;
            }
        }
        if !changed {
            return m;
        }
    }
}

fn leaves(nfa: &Nfa, first: &[(parse::Set, u8)], minlen: &[u32]) -> Vec<Leave> {
    let mut out = vec![Leave { kind: LV_NONE, overlap: false, b: [0; 3], min_out: 0 }; nfa.st.len()];
    for (i, s) in nfa.st.iter().enumerate() {
        if let St::Split(a, b) = *s {
            if (first[a as usize].1 | first[b as usize].1) & F_ASSERT != 0 {
                out[i].kind = LV_ASSERT;
            } else if let St::Byte(set, back) = nfa.st[a as usize] {
                if back as usize == i {
                    let set = &nfa.sets[set as usize];
                    let mut l = Leave { kind: LV_SET, overlap: false, b: [0; 3], min_out: minlen[b as usize] };
                    l.overlap = set.iter().zip(first[b as usize].0.iter()).any(|(x, y)| x & y != 0);
                    let k: u32 = set.iter().map(|w| w.count_ones()).sum();
                    if k >= 253 {
                        let mut j = 0;
                        for c in 0..=255u8 {
                            if !parse::set_has(set, c) {
                                l.b[j] = c;
                                j += 1;
                            }
                        }
                        l.kind = LV_ALL + j as u8;
                    }
                    out[i] = l;
                }
            }
        }
    }
    out
}

/// gnulib update_regs at a group's end
#[inline]
fn close_reg(regs: &mut Regs, prev: &mut Regs, g: usize, p: isize, opt: bool, track: bool) {
    if regs[g].0 < p {
        regs[g].1 = p;
        // (the copy is only ever read at the end of an optional group)
        if track {
            prev.clone_from(regs);
        }
    } else if opt && prev[g].0 != -1 {
        regs.clone_from(prev);
    } else {
        regs[g].1 = p;
    }
}

struct Bt<'a> {
    nfa: &'a Nfa,
    buf: &'a [u8],
    n: usize,
    best_end: isize,
    /// no match from this start ends after this
    bound: isize,
    bool_mode: bool,
    done: bool,
    memo: bool,
    /// steps left before giving up (the run without the memo)
    steps: u64,
    /// the interned value of (regs, prev), kept only with the memo
    id: u32,
    st: &'a mut BtState,
}

impl<'a> Bt<'a> {
    fn ctx(&self, pos: usize) -> (u8, u8) {
        let l = if pos == 0 { CTX_EDGE } else { byte_ctx(self.buf[pos - 1]) };
        let r = if pos == self.buf.len() { CTX_EDGE } else { byte_ctx(self.buf[pos]) };
        (l, r)
    }
    fn intern(&mut self) -> u32 {
        let st = &mut *self.st;
        let mask = st.key_mask;
        let mut key = std::mem::take(&mut st.ikey);
        key.clear();
        let part = |r: &Regs, key: &mut Vec<(isize, isize)>| key.extend(r.iter().enumerate().skip(1).filter(|(i, _)| *i > 64 || mask >> (i - 1) & 1 != 0).map(|(_, x)| *x));
        part(&st.regs, &mut key);
        if st.track {
            part(&st.prev, &mut key);
        }
        if let Some(&id) = st.intern.get(&key[..]) {
            st.ikey = key;
            return id;
        }
        self.st.ikey = key;
        // The memory is bounded (`full`).  The numbers go on (one that the
        // trail still holds must never come to mean other registers);
        // should they run out, the search goes on without.
        self.room();
        if self.st.next_id == BT_NO_ID {
            self.memo = false;
            return BT_NO_ID;
        }
        let n = self.st.next_id;
        self.st.next_id += 1;
        let key: Box<[(isize, isize)]> = self.st.ikey[..].into();
        self.st.intern.insert(key, n);
        n
    }
    /// The steps without the memory are used up: the search goes on with
    /// it.  What was walked before is not in it, and is not asked of it;
    /// the registers on the trail have no name yet (`BT_NO_ID`) and get
    /// one when the search comes back to them.
    #[cold]
    #[inline(never)]
    fn take_up(&mut self) {
        let st = &mut *self.st;
        if st.memo.capacity() > 1 << 12 || st.intern.capacity() > 1 << 12 || st.cover.capacity() > 1 << 12 {
            st.memo = Default::default();
            st.intern = Default::default();
            st.cover = Default::default();
        }
        st.memo.clear();
        st.marks = 0;
        st.intern.clear();
        st.cover.clear();
        st.next_id = 0;
        if st.forks == 0 {
            st.forks = std::cmp::max(1, self.nfa.st.iter().filter(|s| matches!(s, St::Split(..))).count());
        }
        st.lim = std::cmp::max(16, st.forks.saturating_mul(st.room0).saturating_mul(BT_ROOM.0) / BT_ROOM.1);
        st.base = 0;
        st.paid = 0;
        self.steps = u64::MAX;
        self.memo = true;
        self.id = BT_NO_ID;
    }
    /// The number of the registers as the memory knows them, given when
    /// first asked: a group of the key that opens or ends leaves no number
    /// behind (`BT_NO_ID`), and a path that comes to no fork before the
    /// next change never needs one (a group closed right before its
    /// back-reference, at every end the search tries).
    #[inline]
    fn key_id(&mut self) -> u32 {
        if self.id == BT_NO_ID {
            self.id = self.intern();
        }
        self.id
    }
    /// Can the text `s..e` of a group stand again at `lo` or later.  A
    /// group whose end every way on reads again, after a way with a fork,
    /// is asked this at its end (see `bt_again`): where the text stands
    /// nowhere further on, no way from here matches, and the search does
    /// not walk them, once for every end the group can have.  (A group
    /// from one start that can end at every place makes as many keys of
    /// the memory as there are ends, and the walk between the group and
    /// its back-reference is made for each.)
    ///
    /// Asked in a search with the memory (a long one): one pass over the
    /// buffer from the group's start, made when the start is first asked
    /// for (`Z_ASKED`), tells for every place the longest text from the
    /// start that stands there or later (the Z-function of the buffer from
    /// the start, and its maximum from each place on).  Where the text
    /// must end the buffer (`end`), the Z-function itself tells whether
    /// it does, and from `lo` or later.
    #[cold]
    #[inline(never)]
    fn recurs(&mut self, s: usize, e: usize, lo: usize, end: bool) -> bool {
        let len = e - s;
        if len == 0 {
            return true;
        }
        let buf = self.buf;
        if lo + len > buf.len() {
            return false;
        }
        let st = &mut *self.st;
        if st.z_at != s || st.zs.is_empty() {
            if st.z_at != s {
                st.z_at = s;
                st.z_asked = 0;
                st.zs.clear();
            }
            st.z_asked += 1;
            if st.z_asked < Z_ASKED {
                return true;
            }
            z_max(&buf[s..], &mut st.zs, if st.again_end { Some(&mut st.zr) } else { None });
        }
        let r = if end { st.zr[buf.len() - len - s] as usize >= len } else { st.zs[lo - s] as usize >= len };
        // (debug builds: for the first 2,000 short texts of a process and
        // every 61st beyond, the answer is what a search for the text says;
        // checking every one made a debug run of a fuzzer 5 times slower)
        #[cfg(debug_assertions)]
        {
            static TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let t = TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if len <= 1 << 12 && (t < 2000 || t % 61 == 0) {
                let want = if end { buf.ends_with(&buf[s..e]) } else { memchr::memmem::find(&buf[lo..], &buf[s..e]).is_some() };
                assert_eq!(r, want, "the text stands again");
            }
        }
        r
    }
    /// `seen` for a way out that `leave_loop` tries, at one of the last 32
    /// places of a run (where the short way can stand): such marks are at
    /// most 32 for an entry of `cover`, and are not counted against the
    /// room (`marks`): they would fill it with places asked for by nothing
    /// but the short way, and have it emptied.
    #[inline]
    fn mark(&mut self, node: u32, pos: usize) -> bool {
        let id = self.key_id();
        if id == BT_NO_ID {
            return false;
        }
        let new = self.st.memo.insert((node, pos as u32, id));
        self.st.marks += new as usize;
        self.st.paid += !new as usize;
        !new
    }
    /// true: seen before
    #[inline]
    fn seen(&mut self, node: u32, pos: usize) -> bool {
        self.room();
        let id = self.key_id();
        if id == BT_NO_ID {
            return false;
        }
        let seen = !self.st.memo.insert((node, pos as u32, id));
        self.st.paid += seen as usize;
        seen
    }
    /// before an entry is added
    #[inline]
    fn room(&mut self) {
        if self.st.memo.len() - self.st.marks + self.st.cover.len() + self.st.intern.len() >= self.st.lim {
            self.full();
        }
    }
    #[cold]
    #[inline(never)]
    fn full(&mut self) {
        let st = &mut *self.st;
        let total = st.memo.len() - st.marks + st.cover.len() + st.intern.len();
        if st.paid.saturating_mul(BT_PAY.0) >= (total - st.base).saturating_mul(BT_PAY.1) {
            st.lim = st.lim.saturating_mul(2);
            st.base = total;
        } else {
            // (a name forgotten is given a new number when its registers
            // come again: what the other two hold under the old one is
            // dead, and goes with it)
            st.memo.clear();
            st.marks = 0;
            st.cover.clear();
            st.intern.clear();
            st.base = 0;
        }
        st.paid = 0;
    }
    /// before the register of group `g` (its index) changes
    #[inline]
    fn save(&mut self, g: usize) {
        if !self.st.track {
            // (the end of a group changes nothing but its own register)
            self.st.trail.push(self.st.regs[g]);
            self.st.trail_g.push(g as u32);
            self.st.trail_id.push(self.id);
            return;
        }
        self.st.trail.extend_from_slice(&self.st.regs);
        self.st.trail.extend_from_slice(&self.st.prev);
        self.st.trail_id.push(self.id);
    }
    /// After a search that found nothing: the registers as they were
    /// before it.  All that it changed and has not put back is on the
    /// trail, and the search from the next place need not set them anew.
    #[inline]
    fn rewind(&mut self) {
        let n = self.n;
        let st = &mut *self.st;
        if !st.track {
            while let Some(g) = st.trail_g.pop() {
                st.regs[g as usize] = st.trail.pop().unwrap();
            }
        } else if !st.trail_id.is_empty() {
            st.regs.copy_from_slice(&st.trail[..n]);
            st.prev.copy_from_slice(&st.trail[n..2 * n]);
        }
        debug_assert!(st.regs.iter().chain(st.prev.iter()).all(|r| *r == (-1, -1)), "a register changed and not on the trail");
    }
    #[inline]
    fn unwind(&mut self, mark: usize) {
        if !self.st.track {
            while self.st.trail_id.len() > mark {
                self.id = self.st.trail_id.pop().unwrap();
                let g = self.st.trail_g.pop().unwrap();
                self.st.regs[g as usize] = self.st.trail.pop().unwrap();
            }
            return;
        }
        while self.st.trail_id.len() > mark {
            self.id = self.st.trail_id.pop().unwrap();
            let t = self.st.trail.len();
            let n = self.n;
            self.st.prev.copy_from_slice(&self.st.trail[t - n..]);
            self.st.regs.copy_from_slice(&self.st.trail[t - 2 * n..t - n]);
            self.st.trail.truncate(t - 2 * n);
        }
    }
    /// The bytes that must stand where the way `b` is taken, as far as they
    /// are known without a choice: single bytes, and the text of a group
    /// already closed that a back-reference asks for again.
    fn needle(&mut self, mut b: u32, mut touched: u64) -> (u32, u64) {
        let mut out = std::mem::take(&mut self.st.needle);
        out.clear();
        while out.len() < 256 {
            match self.nfa.st[b as usize] {
                St::Eps(nx) => b = nx,
                St::Open(g, nx) => {
                    // (a group past the 64th marks a lower one too: only ever a shorter needle)
                    touched |= 1 << (g & 63);
                    b = nx;
                }
                St::Close(g, opt, nx) => {
                    // (an empty round of an optional group puts every register back)
                    touched |= if opt && self.st.track { u64::MAX } else { 1 << (g & 63) };
                    b = nx;
                }
                St::Byte(set, nx) => match parse::one_byte(&self.nfa.sets[set as usize]) {
                    Some(c) => {
                        out.push(c);
                        b = nx;
                    }
                    None => break,
                },
                St::Backref(g, nx) => {
                    let (so, eo) = self.st.regs[g as usize + 1];
                    if self.nfa.icase || touched >> (g & 63) & 1 != 0 || so < 0 || eo < so {
                        break;
                    }
                    // (a part of a long text is enough to look for, and
                    // nothing is known to follow a part)
                    let room = 256 - out.len();
                    if (eo - so) as usize > room {
                        out.extend_from_slice(&self.buf[so as usize..so as usize + room]);
                        break;
                    }
                    out.extend_from_slice(&self.buf[so as usize..eo as usize]);
                    b = nx;
                }
                _ => break,
            }
        }
        self.st.needle = out;
        (b, touched)
    }
    /// Can the loop `node` (a fork that every path leaves by `b`) be left at
    /// `pos` or later: do the bytes that must stand where it is left stand
    /// anywhere before `limit`.  The first 16 of them are looked for and
    /// the place found is kept: forks reached one after the other with
    /// the same 16 bytes to come (the rounds of one loop; the same loop
    /// after a group ended elsewhere) share one pass over the buffer.
    ///
    /// What the question costs is taken from the steps the search has left
    /// (`BT_STEP` instructions to a step, roughly: a search without the
    /// memory is given up by its steps, and one that asks this at every
    /// fork with a long text to look for is not cheap by the step).
    fn can_leave(&mut self, node: u32, b: u32, pos: usize, limit: usize) -> bool {
        let mut work = 0;
        let r = self.can_leave_at(node, b, pos, limit, &mut work);
        self.steps = self.steps.saturating_sub((work / BT_STEP) as u64);
        r
    }
    fn can_leave_at(&mut self, node: u32, mut b: u32, pos: usize, limit: usize, work: &mut usize) -> bool {
        let mut touched = self.st.heads[node as usize];
        let mut turns = 0;
        let (k, at) = loop {
            let at;
            (at, touched) = self.needle(b, touched);
            let k = self.st.needle.len();
            // (a needle: its bytes copied, the nodes read)
            *work += 32 + k / 2;
            if k > 0 {
                break (k, at);
            }
            // nothing known to stand at the way out, which is a loop
            // again: what must stand where that one is left stands later
            match self.nfa.st[at as usize] {
                St::Split(_, b2) if self.st.heads[at as usize] != u64::MAX && turns < 8 => {
                    touched |= self.st.heads[at as usize];
                    b = b2;
                    turns += 1;
                }
                _ => return true,
            }
        };
        if limit - pos < k {
            return false;
        }
        let st = &mut *self.st;
        let w = std::cmp::min(k, 16);
        let short = &st.needle[..w];
        // (an occurrence must begin by `last`)
        let last = limit - k;
        // (a search: its start, and a quarter of an instruction a byte)
        let mut find = |from: usize, to: usize| -> usize {
            // the first place in from..=to
            if from > to {
                return usize::MAX;
            }
            *work += 64 + (to + w - from) / 4;
            memchr::memmem::find(&self.buf[from..to + w], short).map_or(usize::MAX, |i| from + i)
        };
        if st.ahead.as_slice() == short && pos <= st.ahead_at {
            if pos < st.ahead_from {
                let x = find(pos, std::cmp::min(st.ahead_from - 1, last));
                if x != usize::MAX {
                    st.ahead_at = x;
                }
                st.ahead_from = pos;
            }
        } else {
            let x = find(pos, last);
            st.ahead.clear();
            st.ahead.extend_from_slice(short);
            st.ahead_from = pos;
            st.ahead_at = x;
        }
        if st.ahead_at == usize::MAX || st.ahead_at > last {
            return false;
        }
        // the whole of them, from the place where their start stands
        if k != w {
            *work += 64 + (limit - st.ahead_at) / 4;
            if memchr::memmem::find(&self.buf[st.ahead_at..limit], &st.needle).is_none() {
                return false;
            }
        }
        // Those bytes end at a loop again (`\n\(.*\n\)*{v -*\1|`: after
        // `{v ` the loop `-*`): what must stand where that loop is left
        // stands somewhere behind their first place.  The place found is
        // kept, as above: a later fork with the same bytes to come asks
        // from further on, and up to the place found the answer is the same.
        let from = st.ahead_at + k;
        let b2 = match self.nfa.st[at as usize] {
            St::Split(_, b2) if st.heads[at as usize] != u64::MAX => b2,
            _ => return true,
        };
        touched |= st.heads[at as usize];
        self.needle(b2, touched);
        let st = &mut *self.st;
        let k2 = st.needle.len();
        // (the needle, and its comparison with the one before)
        *work += 32 + k2;
        if k2 == 0 {
            return true;
        }
        if limit - from < k2 {
            return false;
        }
        if st.far == st.needle && (st.far_at == usize::MAX || from <= st.far_at) {
            if from < st.far_from {
                // (asked from further back: only what lies between is read)
                let to = std::cmp::min(limit, st.far_from + k2 - 1);
                *work += 64 + (to - from) / 4;
                if let Some(i) = memchr::memmem::find(&self.buf[from..to], &st.needle) {
                    st.far_at = from + i;
                }
                st.far_from = from;
            }
        } else {
            *work += 64 + (limit - from) / 4;
            st.far_at = memchr::memmem::find(&self.buf[from..limit], &st.needle).map_or(usize::MAX, |i| from + i);
            st.far_from = from;
            st.far.clear();
            st.far.extend_from_slice(&st.needle);
        }
        st.far_at != usize::MAX
    }
    /// The ways out (`b`) of the loop `node` whose run began at `pos` and
    /// can go on to `q`: from `q` down.
    /// The searcher kept for `needle` (`BT_KEEP`): made from the second
    /// search for the same bytes on (out of line: `leave_loop` is inlined
    /// into `dfs`, and this is not its hot part)
    #[cold]
    #[inline(never)]
    fn kept_finder(&mut self, needle: &[u8]) -> (Vec<u8>, Option<memchr::memmem::Finder<'static>>) {
        let mut slot = self.st.finder.take().unwrap_or_default();
        if slot.0 != needle {
            slot.0.clear();
            slot.0.extend_from_slice(needle);
            slot.1 = None;
        } else if slot.1.is_none() {
            slot.1 = Some(memchr::memmem::Finder::new(needle).into_owned());
        }
        slot
    }
    fn leave_loop(&mut self, node: u32, b: u32, pos: usize, q: usize, limit: usize) {
        let f = self.st.first[b as usize];
        // A run entered before at a lower place, with the same key: every
        // way out from here up has been started (a way out that is still
        // being walked is below every place it can lead to, or is this
        // very place reached again without a byte taken).
        let mut q_top = q;
        let id = if self.memo { self.key_id() } else { BT_NO_ID };
        if id != BT_NO_ID {
            self.room();
            match self.st.cover.insert((node, q as u32, id), pos as u32) {
                Some(low) if low as usize <= pos => {
                    self.st.cover.insert((node, q as u32, id), low);
                    self.st.paid += 1;
                    return;
                }
                Some(low) => {
                    self.st.paid += 1;
                    q_top = low as usize - 1
                }
                None => {}
            }
        }
        let tries = |me: &mut Self, r: usize| -> bool {
            // true: stop
            // (marked for the short way, below, which only ever stands at
            // the last 32 places of a run: a mark for every place tried
            // would fill the memory with places asked for by nothing else)
            if r < q && r + 32 > q && me.memo && me.mark(node, r) {
                return false;
            }
            let mark = me.st.trail_id.len();
            me.dfs(b, r);
            if me.done {
                return true;
            }
            me.unwind(mark);
            false
        };
        let (nk, nb) = (self.st.loops[node as usize].nk, self.st.loops[node as usize].nb);
        if nk == NK_ONE {
            // (the one byte is known from the regex alone)
            let mut end = std::cmp::min(q_top + 1, limit);
            while end > pos {
                match memchr::memrchr(nb, &self.buf[pos..end]) {
                    Some(i) => {
                        if tries(self, pos + i) {
                            break;
                        }
                        end = pos + i;
                    }
                    None => break,
                }
            }
            return;
        }
        if nk != NK_NONE {
            let (at, touched) = self.needle(b, 0);
            let k = self.st.needle.len();
            debug_assert!(nk == NK_ASK || k > 1);
            if k > 0 {
                // only where those bytes stand (and end by `limit`) can the way out get anywhere
                let needle = std::mem::take(&mut self.st.needle);
                let mut end = std::cmp::min(q_top + k, limit);
                // (and only where what stands behind a second loop does)
                match self.leave_far(node, b, pos, q, &needle, at, touched, end, limit) {
                    None => {}
                    Some(None) => {
                        self.st.needle = needle;
                        return;
                    }
                    Some(Some(e)) => end = e,
                }
                // (the bytes searched past the first BT_SCAN are taken from
                // the steps the search has left, as `can_leave` does: a
                // search without the memory that searches far at every
                // fork is not short)
                if k == 1 {
                    let top = end;
                    while let Some(i) = memchr::memrchr(needle[0], &self.buf[pos..end]) {
                        if tries(self, pos + i) {
                            break;
                        }
                        end = pos + i;
                    }
                    self.steps = self.steps.saturating_sub(((top - pos).saturating_sub(BT_SCAN) / BT_STEP) as u64);
                } else {
                    // (the search goes forward, piece by piece from the
                    // last: forward is the one that is fast)
                    const PIECE: usize = 1 << 14;
                    // (a searcher for many bytes is kept from the second
                    // search for the same bytes on: most are searched for
                    // once, and a searcher for a few is made in no time)
                    let slot = if k >= BT_KEEP { self.kept_finder(&needle) } else { Default::default() };
                    let here;
                    let finder = match &slot.1 {
                        Some(f) => f,
                        None => {
                            here = memchr::memmem::Finder::new(&needle);
                            &here
                        }
                    };
                    let mut found = std::mem::take(&mut self.st.found);
                    // the occurrences that begin in [lo, hi)
                    let mut hi = end + 1 - std::cmp::min(k, end + 1);
                    'pieces: while hi > pos {
                        let lo = std::cmp::max(pos, hi.saturating_sub(PIECE));
                        found.clear();
                        let hay = &self.buf[lo..hi + k - 1];
                        self.steps = self.steps.saturating_sub((hay.len().saturating_sub(BT_SCAN) / BT_STEP) as u64);
                        let mut at = 0;
                        while let Some(i) = finder.find(&hay[at..]) {
                            found.push((lo + at + i) as u32);
                            at += i + 1;
                        }
                        for &r in found.iter().rev() {
                            if tries(self, r as usize) {
                                break 'pieces;
                            }
                        }
                        hi = lo;
                    }
                    self.st.found = found;
                    if k >= BT_KEEP {
                        self.st.finder = Some(slot);
                    }
                }
                self.st.needle = needle;
                return;
            }
        }
        let mut r = q_top;
        loop {
            let can = f.1 != 0 || (r < self.buf.len() && parse::set_has(&f.0, self.buf[r]));
            if can && tries(self, r) {
                return;
            }
            if r == pos {
                return;
            }
            r -= 1;
        }
    }
    /// The way out `b` of the loop `node` at `r`, as `leave_loop` tries
    /// it: true, stop.
    #[inline]
    fn try_way(&mut self, node: u32, b: u32, r: usize, q: usize) -> bool {
        if r < q && r + 32 > q && self.memo && self.mark(node, r) {
            return false;
        }
        let mark = self.st.trail_id.len();
        self.dfs(b, r);
        if self.done {
            return true;
        }
        self.unwind(mark);
        false
    }
    /// The ways out of the loop `node` (run from `pos`, to `q`) when the
    /// bytes behind it, `needle` (`k` of them, to the node `at`), end at
    /// a loop again, and behind that loop stand bytes known now (`far`:
    /// single bytes and the text of a group closed before, which the
    /// back-reference asks for again: `.*{v \(-[0-9]*\)|\2}`).  A way out
    /// at `r` gets anywhere only where `far` stands at `r + k` or later.
    ///
    /// Where the second loop is over one set of bytes, `far` stands right
    /// where its run ends: after bytes of the set only, from `r + k` on.
    /// So the places of `far` are found from the last one down (a search
    /// for many bytes, at the speed of memchr), the run of the set before
    /// each is read back to where it begins, `s`, and only the ways out
    /// whose `needle` ends in `s..=f` are tried: from the highest down, as
    /// `leave_loop` tries them all.  A way out between two such windows
    /// has no `far` where its second loop can be left, and leads nowhere.
    /// Where the loop is another, only the last place of `far` is known
    /// to bound the ways out: their `needle` ends by it.
    ///
    /// None: no such loop (nothing done); Some(None): every way out was
    /// tried, or the search stopped; Some(Some(e)): the ways out to try
    /// are those whose `needle` ends by `e`.
    #[allow(clippy::too_many_arguments)]
    fn leave_far(&mut self, node: u32, b: u32, pos: usize, q: usize, needle: &[u8], at: u32, touched: u64, end: usize, limit: usize) -> Option<Option<usize>> {
        let b2 = match self.nfa.st[at as usize] {
            St::Split(_, b2) if self.st.heads[at as usize] != u64::MAX => b2,
            _ => return None,
        };
        let touched = touched | self.st.heads[at as usize];
        // (the caller has taken the needle: this one is written in its place)
        self.needle(b2, touched);
        let far = std::mem::take(&mut self.st.needle);
        let k = needle.len();
        let k2 = far.len();
        // (the longer bytes are looked for: they stand at fewer places, as
        // a rule.  `{D\2 \3|-[0-9]*}`, where `far` is `}` alone, is 4 to 5
        // times slower through `far`)
        if k2 <= k {
            self.st.needle = far;
            return None;
        }
        // (a loop over every byte bounds nothing but by the last place)
        let set = {
            let l = &self.st.loops[at as usize];
            if l.rkind != LV_NONE && l.rkind != LV_ALL { Some((l.rkind, l.rb, l.rset)) } else { None }
        };
        // `far` begins at `pos + k` or later and ends by `limit`
        let lo_f = pos + k;
        if limit < lo_f + k2 {
            self.st.needle = far;
            return Some(None);
        }
        const PIECE: usize = 1 << 14;
        let finder = memchr::memmem::Finder::new(&far);
        let mut found = std::mem::take(&mut self.st.found);
        // the places of `far` still to look at: [lo_f, fh); the ways out
        // still to try: those whose `needle` ends by `hi`
        let mut fh = limit - k2 + 1;
        let mut hi = end;
        let mut work = 0usize;
        let mut out = Some(None);
        'pieces: while fh > lo_f && hi >= lo_f {
            let lo = std::cmp::max(lo_f, fh.saturating_sub(PIECE));
            found.clear();
            let hay = &self.buf[lo..fh + k2 - 1];
            work += 64 + hay.len() / 4;
            let mut a = 0;
            while let Some(i) = finder.find(&hay[a..]) {
                found.push((lo + a + i) as u32);
                a += i + 1;
            }
            for x in (0..found.len()).rev() {
                let f = found[x] as usize;
                if f >= fh {
                    continue;
                }
                let (kind, rb, set) = match &set {
                    Some(s) => s,
                    None => {
                        out = Some(Some(std::cmp::min(hi, f)));
                        break 'pieces;
                    }
                };
                // back over the run to its start (where the set lacks one
                // to three bytes: to the last of them)
                let back = &self.buf[lo_f..f];
                let s = lo_f
                    + match *kind {
                        LV_ONE => memchr::memrchr(rb[0], back).map_or(0, |i| i + 1),
                        LV_TWO => memchr::memrchr2(rb[0], rb[1], back).map_or(0, |i| i + 1),
                        LV_THREE => memchr::memrchr3(rb[0], rb[1], rb[2], back).map_or(0, |i| i + 1),
                        _ => back.iter().rposition(|&c| !parse::set_has(set, c)).map_or(0, |i| i + 1),
                    };
                work += (f - s) / 4;
                // the ways out r whose `needle` ends in s..=min(f, hi)
                let mut e = std::cmp::min(f, hi);
                while e >= s {
                    match memchr::memrchr(needle[0], &self.buf[s - k..e - k + 1]) {
                        Some(i) => {
                            let r = s - k + i;
                            work += 8 + k;
                            if &self.buf[r..r + k] == needle && self.try_way(node, b, r, q) {
                                break 'pieces;
                            }
                            if r + k == s {
                                break;
                            }
                            e = r + k - 1;
                        }
                        None => break,
                    }
                }
                // (s >= lo_f > 0)
                hi = s - 1;
                fh = s;
            }
            fh = std::cmp::min(fh, lo);
        }
        self.st.found = found;
        self.st.needle = far;
        self.steps = self.steps.saturating_sub((work / BT_STEP) as u64);
        out
    }
    fn dfs(&mut self, mut node: u32, mut pos: usize) {
        loop {
            if self.steps == 0 {
                // (with the memory there are steps without end; and should
                // its names run out, the search goes on without, to its end)
                if !self.memo && self.st.next_id != BT_NO_ID {
                    self.take_up();
                } else {
                    self.steps = u64::MAX;
                }
            }
            self.steps -= 1;
            match self.nfa.st[node as usize] {
                St::Match => {
                    if self.bool_mode {
                        self.done = true;
                    } else if (pos as isize) > self.best_end {
                        self.best_end = pos as isize;
                        self.st.best.clone_from(&self.st.regs);
                        if self.best_end == self.bound {
                            // the first path, in priority order, to the longest end there can be
                            self.done = true;
                        }
                    }
                    return;
                }
                St::Byte(set, nx) => {
                    // (no match from this start ends after `bound`)
                    if (pos as isize) < self.bound && parse::set_has(&self.nfa.sets[set as usize], self.buf[pos]) {
                        pos += 1;
                        node = nx;
                    } else {
                        return;
                    }
                }
                St::Eps(nx) => node = nx,
                St::Assert(a, nx) => {
                    let (l, r) = self.ctx(pos);
                    if !assert_ok(a, l, r, self.nfa.multiline) {
                        return;
                    }
                    node = nx;
                }
                St::Split(a, b) => {
                    // a loop over one set of bytes runs for as long as the
                    // byte is in the set and the way out cannot take it
                    // a loop that cannot be left from here on leads nowhere
                    // (asked every time once the search has grown long;
                    // before that, as often as the answer has been no: a
                    // yes doubles the forks let by before the next question)
                    if self.st.loops[node as usize].head {
                        if self.st.lv_wait > 0 && !self.memo {
                            self.st.lv_wait -= 1;
                        } else {
                            let limit = std::cmp::max(pos, self.bound as usize);
                            if !self.can_leave(node, b, pos, limit) {
                                self.st.lv_backoff = 0;
                                return;
                            }
                            self.st.lv_backoff = self.st.lv_backoff.saturating_mul(2).saturating_add(1);
                            self.st.lv_wait = self.st.lv_backoff;
                        }
                    }
                    let lp = &self.st.loops[node as usize];
                    let find = |kind: u8, b: &[u8; 3], set: &parse::Set, rest: &[u8]| match kind {
                        LV_ALL => rest.len(),
                        LV_ONE => find::first::<1>([b[0]; 3], rest).unwrap_or(rest.len()),
                        LV_TWO => find::first::<2>([b[0], b[1], 0], rest).unwrap_or(rest.len()),
                        LV_THREE => find::first::<3>([b[0], b[1], b[2]], rest).unwrap_or(rest.len()),
                        _ => rest.iter().position(|&c| !parse::set_has(set, c)).unwrap_or(rest.len()),
                    };
                    // (no match from this start ends after `bound`)
                    let limit = std::cmp::max(pos, self.bound as usize);
                    if lp.kind != LV_NONE {
                        pos += find(lp.kind, &lp.b, &lp.set, &self.buf[pos..limit]);
                    }
                    // Where the loop can go on and the way out can be
                    // taken too, and the loop has far to go: the ways out
                    // are tried from the longest run down, as going round
                    // once more before leaving does, but each place is
                    // found by a search for what must follow the loop
                    // there, and a long buffer is not walked byte by byte,
                    // forth and then back.
                    if lp.rkind != LV_NONE && limit - pos >= 32 {
                        let q = pos + find(lp.rkind, &lp.rb, &lp.rset, &self.buf[pos..limit]);
                        if q - pos >= 32 {
                            self.leave_loop(node, b, pos, q, limit);
                            return;
                        }
                    }
                    // a way that cannot take the next byte is no choice:
                    // only where both can is there something to come back to
                    let c = if pos < self.buf.len() { self.buf[pos] as usize } else { 256 };
                    let can = |n: u32| {
                        let f = &self.st.first[n as usize];
                        f.1 != 0 || (c < 256 && f.0[c >> 6] >> (c & 63) & 1 != 0)
                    };
                    if !can(a) {
                        if !can(b) {
                            return;
                        }
                        node = b;
                        continue;
                    }
                    if !can(b) {
                        node = a;
                        continue;
                    }
                    if self.memo && self.seen(node, pos) {
                        return;
                    }
                    let mark = self.st.trail_id.len();
                    self.dfs(a, pos);
                    if self.done {
                        return;
                    }
                    self.unwind(mark);
                    node = b;
                }
                St::Open(g, nx) => {
                    self.save(g as usize + 1);
                    self.st.regs[g as usize + 1] = (pos as isize, -1);
                    if self.memo && (g > 63 || self.st.key_mask >> g & 1 != 0) {
                        self.id = BT_NO_ID;
                    }
                    node = nx;
                }
                St::Close(g, opt, nx) => {
                    self.save(g as usize + 1);
                    close_reg(&mut self.st.regs, &mut self.st.prev, g as usize + 1, pos as isize, opt, self.st.track);
                    if self.memo {
                        if self.st.track || g > 63 || self.st.key_mask >> g & 1 != 0 {
                            self.id = BT_NO_ID;
                        }
                        let gap = self.st.again[node as usize];
                        if gap != u32::MAX && !self.recurs(self.st.regs[g as usize + 1].0 as usize, pos, pos + (gap & !AGAIN_END) as usize, gap & AGAIN_END != 0) {
                            return;
                        }
                    }
                    node = nx;
                }
                St::Backref(g, nx) => {
                    let (so, eo) = self.st.regs[g as usize + 1];
                    if so < 0 || eo < 0 {
                        return;
                    }
                    let n = (eo - so) as usize;
                    if self.bound - (pos as isize) < n as isize {
                        return;
                    }
                    let a = &self.buf[so as usize..eo as usize];
                    let b = &self.buf[pos..pos + n];
                    let same = if self.nfa.icase { a.eq_ignore_ascii_case(b) } else { a == b };
                    if !same {
                        return;
                    }
                    pos += n;
                    node = nx;
                }
            }
        }
    }
}

/// forward scans by (miss/hit, unanchored/anchored): calls, bytes stepped, bytes skipped
#[cfg(feature = "prof")]
pub static mut PROF_SELF: u64 = 0;
/// self-loop steps: all; in runs of 8+, 16+, 32+, 64+ (bytes, runs)
pub static mut PROF_LOOP: [(u64, u64); 5] = [(0, 0); 5];
#[cfg(feature = "prof")]
#[inline]
unsafe fn prof_self() {
    let r = PROF_SELF;
    if r > 0 {
        PROF_LOOP[0].0 += r;
        PROF_LOOP[0].1 += 1;
        for (i, k) in [8u64, 16, 32, 64].iter().enumerate() {
            if r >= *k {
                PROF_LOOP[i + 1].0 += r;
                PROF_LOOP[i + 1].1 += 1;
            }
        }
        PROF_SELF = 0;
    }
}
pub static mut PROF_WF: [u64; 2] = [0; 2];
pub static mut PROF_PRE: [u64; 6] = [0; 6];
pub static mut PROF_FWD: [(u64, u64, u64); 4] = [(0, 0, 0); 4];
#[cfg(feature = "prof")]
pub static mut PROF_SKIP: [(u64, u64); 5] = [(0, 0); 5];
/// backward scans (span, caps): calls, bytes stepped, bytes of the match; nodes walked
#[cfg(feature = "prof")]
pub static mut PROF_BACK: [(u64, u64, u64); 2] = [(0, 0, 0); 2];
#[cfg(feature = "prof")]
pub static mut PROF_WALK: u64 = 0;
/// 1: every backward scan twice, 2: every walk twice, 3: the forward scan of a caps/backward call once more
#[cfg(feature = "prof")]
pub static mut PROF_REP: u8 = 0;
#[cfg(feature = "prof")]
extern "C" {
    fn mach_absolute_time() -> u64;
}
#[cfg(feature = "prof")]
unsafe fn ticks() -> u64 {
    mach_absolute_time()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(pat: &str, ere: bool, text: &str) -> Option<Vec<(isize, isize)>> {
        let p = parse::parse(pat.as_bytes(), ere, false, false).unwrap();
        let mut r = Regex::new(p, false, false);
        let mut regs = Regs::new();
        if r.exec(text.as_bytes(), 0, Mode::Caps, &mut regs, &mut Occ::new()) { Some(regs) } else { None }
    }

    #[test]
    fn gnulib_groups() {
        // DESIGN.md section 2: the cases that tell gnulib from POSIX and from Perl
        assert_eq!(caps("^((a|aa)){1,2}$", true, "aaa").unwrap()[1..3], [(1, 3), (1, 3)]);
        assert_eq!(caps("^((a|aa)){1,3}$", true, "aaa").unwrap()[1..3], [(2, 3), (2, 3)]);
        assert_eq!(caps("^((a)?b)*$", true, "abb").unwrap()[1..3], [(2, 3), (0, 1)]);
    }

    #[test]
    fn leftmost_longest() {
        assert_eq!(caps("x*|y", true, "y").unwrap()[0], (0, 1));
        assert_eq!(caps("a|ab|abc", true, "zabcd").unwrap()[0], (1, 4));
        assert_eq!(caps(r"\(a*\)\1", false, "aaaaa").unwrap()[0], (0, 4));
        assert!(caps("a$", false, "ab").is_none());
    }

    #[test]
    fn refusals_and_errors() {
        let e = |p: &str, ere| parse::parse(p.as_bytes(), ere, false, false).err().unwrap_or_default();
        assert!(e("a$\n", true).starts_with("refused: "));
        assert!(parse::parse(br"^\(a\)*\1", false, false, false).unwrap().backref_unsafe);
        assert!(!e("a{2,1}", true).is_empty() && !e("a{2,1}", true).starts_with("refused"));
        assert!(!e("[:alpha:]", false).is_empty());
        assert!(e("[[:alpha:]]", false).is_empty());
    }
}
