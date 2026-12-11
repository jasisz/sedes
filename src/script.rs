//! The sed script parser, after GNU sed 4.10 compile.c (default mode, not
//! --posix).  Everything sedes does not do exactly as GNU is refused here.

use crate::regex::{parse, Regex};
use std::collections::HashMap;

pub enum ParseError {
    /// GNU sed rejects this script too
    Bad(String),
    /// GNU sed accepts it, sedes does not (yet)
    Refused(String),
}
use ParseError::*;

fn bad<T>(m: &str) -> Result<T, ParseError> {
    Err(Bad(m.to_string()))
}
fn refuse<T>(m: &str) -> Result<T, ParseError> {
    Err(Refused(m.to_string()))
}

pub enum Addr {
    Null,
    Num(u64),
    NumMod(u64, u64),
    Step(u64),
    StepMod(u64),
    Last,
    /// index of the regex site
    Regex(usize),
}

pub enum Rep {
    Lit(Vec<u8>),
    Group(usize),
}

pub struct Subst {
    pub site: usize,
    pub rep: Vec<Rep>,
    pub max_id: usize,
    pub global: bool,
    pub print: bool,
    pub numb: u64,
    pub outf: Option<usize>,
    /// whether the matches after the first go through the loop for
    /// sequences (`Exec::subst_fused`): 0 not looked at, 1 yes, 2 no
    pub fuse: u8,
    /// (of an `s` whose address its regex implies, while that address is
    /// asked every time: `Exec::implied`) one more than the times it has
    /// said yes; 0 otherwise
    pub asked: u8,
}

pub enum Kind {
    Block(usize),
    EndBlock,
    Label,
    B(usize),
    T(usize),
    TT(usize),
    A(Option<Vec<u8>>),
    I(Option<Vec<u8>>),
    C(Option<Vec<u8>>),
    D,
    DD,
    Eq,
    F,
    G,
    GG,
    H,
    HH,
    L(i64),
    N,
    NN,
    P,
    PP,
    Q(i32),
    QQ(i32),
    R(Vec<u8>, bool),
    S(Box<Subst>),
    W(usize),
    WW(usize),
    X,
    Y(Box<[u8; 256]>),
    Z,
}

pub struct Cmd {
    pub a1: Option<Addr>,
    pub a2: Option<Addr>,
    pub bang: bool,
    /// the address is a regex that the regex of the command, an `s`,
    /// implies, and nobody reads the "last regex" it would leave: it
    /// need not be asked (`Exec::implied`)
    pub implied: bool,
    pub kind: Kind,
}

/// One use of a regex in the script.  `engine` None: the empty regex.
pub struct Site {
    pub engine: Option<usize>,
    /// GNU compiled it without groups (an address); see match_regex
    pub no_sub: bool,
}

impl Script {
    /// (icnt) the text of every engine, by its index, and its flags (M, I)
    #[cfg(feature = "icnt")]
    pub fn engine_texts(&self) -> Vec<(usize, Vec<u8>, bool, bool)> {
        self.texts.clone()
    }
}
pub struct Script {
    /// profile: the text of the script, and where each command stands in it
    #[cfg(feature = "prof")]
    pub src: (Vec<u8>, Vec<(u32, u32)>),
    pub cmds: Vec<Cmd>,
    pub sites: Vec<Site>,
    pub engines: Vec<Regex>,
    pub wfiles: Vec<Vec<u8>>,
    pub quiet: bool,
    #[cfg(feature = "icnt")]
    texts: Vec<(usize, Vec<u8>, bool, bool)>,
}

pub struct Opts {
    pub ere: bool,
    pub null_data: bool,
}

struct Rd<'a> {
    d: &'a [u8],
    p: usize,
}
const EOF: i32 = -1;

impl<'a> Rd<'a> {
    fn inchar(&mut self) -> i32 {
        if self.p < self.d.len() {
            self.p += 1;
            self.d[self.p - 1] as i32
        } else {
            self.p += 1;
            EOF
        }
    }
    fn savchar(&mut self, _ch: i32) {
        self.p -= 1;
    }
    fn in_nonblank(&mut self) -> i32 {
        loop {
            let c = self.inchar();
            if c != b' ' as i32 && c != b'\t' as i32 {
                return c;
            }
        }
    }
    fn in_integer(&mut self, mut ch: i32) -> u64 {
        let mut n: u64 = 0;
        while ch >= b'0' as i32 && ch <= b'9' as i32 {
            n = n.saturating_mul(10).saturating_add((ch - b'0' as i32) as u64);
            if n > i64::MAX as u64 {
                n = i64::MAX as u64;
            }
            ch = self.inchar();
        }
        self.savchar(ch);
        n
    }
    fn read_end_of_cmd(&mut self) -> Result<(), ParseError> {
        let ch = self.in_nonblank();
        if ch == b'}' as i32 || ch == b'#' as i32 {
            self.savchar(ch);
        } else if ch != EOF && ch != b'\n' as i32 && ch != b';' as i32 {
            return bad("extra characters after command");
        }
        Ok(())
    }
    fn read_label(&mut self) -> Vec<u8> {
        let mut b = Vec::new();
        let mut ch = self.in_nonblank();
        while ch != EOF && ch != b'\n' as i32 && ch != b' ' as i32 && ch != b'\t' as i32 && ch != b';' as i32 && ch != b'}' as i32 && ch != b'#' as i32 {
            b.push(ch as u8);
            ch = self.inchar();
        }
        self.savchar(ch);
        b
    }
    fn read_filename(&mut self) -> Vec<u8> {
        let mut b = Vec::new();
        let mut ch = self.in_nonblank();
        while ch != EOF && ch != b'\n' as i32 {
            b.push(ch as u8);
            ch = self.inchar();
        }
        b
    }
    fn snarf_char_class(&mut self, b: &mut Vec<u8>) -> i32 {
        let mut ch = self.inchar();
        if ch == b'^' as i32 {
            b.push(ch as u8);
            ch = self.inchar();
        }
        if ch == b']' as i32 {
            b.push(ch as u8);
            ch = self.inchar();
        }
        let mut state = 0;
        let mut delim = 0;
        loop {
            let mut keep = false;
            if ch == EOF || ch == b'\n' as i32 {
                return ch;
            }
            let c = ch as u8;
            match c {
                b'.' | b':' | b'=' => {
                    if state == 1 {
                        delim = c;
                        state = 2;
                        keep = true;
                    } else if state == 2 && c == delim {
                        state = 3;
                        keep = true;
                    }
                }
                b'[' => {
                    if state == 0 {
                        state = 1;
                    }
                    keep = true;
                }
                b']' => {
                    if state == 0 || state == 1 {
                        return ch;
                    } else if state == 3 {
                        state = 0;
                    }
                }
                _ => {}
            }
            if !keep {
                state &= !1;
            }
            b.push(c);
            ch = self.inchar();
        }
    }
    fn match_slash(&mut self, slash: i32, regex: bool) -> Option<Vec<u8>> {
        let mut b = Vec::new();
        loop {
            // what stands before the next byte that means something is taken whole
            if self.p < self.d.len() && (0..256).contains(&slash) {
                let rest = &self.d[self.p..];
                let mut n = memchr::memchr3(slash as u8, b'\\', b'\n', rest).unwrap_or(rest.len());
                if regex {
                    n = memchr::memchr(b'[', &rest[..n]).unwrap_or(n);
                }
                b.extend_from_slice(&rest[..n]);
                self.p += n;
            }
            let mut ch = self.inchar();
            if ch == EOF || ch == b'\n' as i32 {
                if ch == b'\n' as i32 {
                    self.savchar(ch);
                }
                return None;
            }
            if ch == slash {
                return Some(b);
            } else if ch == b'\\' as i32 {
                ch = self.inchar();
                if ch == EOF {
                    return None;
                }
                if ch != b'\n' as i32 && (ch != slash || (!regex && ch == b'&' as i32)) {
                    b.push(b'\\');
                }
                if regex && ch == b'c' as i32 {
                    b.push(ch as u8);
                    let next = self.inchar();
                    if next == EOF {
                        return None;
                    }
                    b.push(next as u8);
                    continue;
                }
            } else if ch == b'[' as i32 && regex {
                b.push(ch as u8);
                ch = self.snarf_char_class(&mut b);
                if ch != b']' as i32 {
                    if ch == b'\n' as i32 {
                        self.savchar(ch);
                    }
                    return None;
                }
            }
            b.push(ch as u8);
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Text {
    Buffer,
    Replacement,
    Regex,
}

fn normalize_text(buf: &[u8], t: Text) -> Result<Vec<u8>, ParseError> {
    let mut q = Vec::with_capacity(buf.len());
    let mut p = 0;
    while p < buf.len() {
        let n = memchr::memchr(b'\\', &buf[p..]).unwrap_or(buf.len() - p);
        q.extend_from_slice(&buf[p..p + n]);
        p += n;
        if p == buf.len() {
            break;
        }
        if buf[p] == b'\\' && p + 1 < buf.len() {
            p += 1;
            match buf[p] {
                b'a' => {
                    q.push(7);
                    p += 1;
                    continue;
                }
                b'f' => {
                    q.push(12);
                    p += 1;
                    continue;
                }
                b'\n' | b'n' => {
                    q.push(b'\n');
                    p += 1;
                    continue;
                }
                b'r' => {
                    q.push(13);
                    p += 1;
                    continue;
                }
                b't' => {
                    q.push(9);
                    p += 1;
                    continue;
                }
                b'v' => {
                    q.push(11);
                    p += 1;
                    continue;
                }
                b'd' | b'x' | b'o' | b'c' => {
                    return refuse("the escapes \\d \\o \\x \\c");
                }
                _ => {
                    if t != Text::Buffer {
                        q.push(b'\\');
                    }
                }
            }
        }
        q.push(buf[p]);
        p += 1;
    }
    Ok(q)
}

struct Jump {
    cmd: usize,
    name: Vec<u8>,
}

pub struct Parser {
    pub opts: Opts,
    cmds: Vec<Cmd>,
    sites: Vec<Site>,
    engines: Vec<Regex>,
    engine_map: HashMap<(Vec<u8>, bool, bool), usize, crate::regex::FxB>,
    /// per engine: has a loop with an empty body
    nullable: Vec<bool>,
    wfiles: Vec<Vec<u8>>,
    blocks: Vec<usize>,
    labels: Vec<(Vec<u8>, usize)>,
    jumps: Vec<Jump>,
    empty_with_groups: bool,
    #[cfg(feature = "prof")]
    src: (Vec<u8>, Vec<(u32, u32)>),
}

impl Parser {
    pub fn new(opts: Opts) -> Parser {
        Parser {
            #[cfg(feature = "prof")]
            src: Default::default(),
            opts,
            cmds: Vec::new(),
            sites: Vec::new(),
            engines: Vec::new(),
            engine_map: HashMap::default(),
            nullable: Vec::new(),
            wfiles: Vec::new(),
            blocks: Vec::new(),
            labels: Vec::new(),
            jumps: Vec::new(),
            empty_with_groups: false,
        }
    }

    fn compile_regex(&mut self, b: &[u8], icase: bool, newline: bool, needed_sub: usize) -> Result<usize, ParseError> {
        #[cfg(feature = "prof")]
        let _t = ProfT(0, std::time::Instant::now());
        if b.is_empty() {
            if icase || newline {
                return bad("cannot specify modifiers on empty regexp");
            }
            if needed_sub > 1 {
                self.empty_with_groups = true;
            }
            self.sites.push(Site { engine: None, no_sub: needed_sub == 0 });
            return Ok(self.sites.len() - 1);
        }
        let re = normalize_text(b, Text::Regex)?;
        if newline && self.opts.null_data {
            return refuse("the M flag together with -z");
        }
        let key = (re, icase, newline);
        let idx = match self.engine_map.get(&key) {
            Some(&i) => i,
            None => {
                #[cfg(feature = "prof")]
                let _t2 = ProfT(1, std::time::Instant::now());
                let p = match parse::parse(&key.0, self.opts.ere, icase, newline) {
                    Ok(p) => p,
                    Err(m) if m.starts_with("refused: ") => return refuse(&m[9..]),
                    Err(m) => return Err(Bad(m)),
                };
                if p.has_backref && (p.backref_unsafe || p.nullable_loop) {
                    return refuse("a back-reference to a group inside a repetition or one that a path can go round, or beside a repetition that can match the empty string, or in a regex that can end both past an assertion and without one");
                }
                self.nullable.push(p.nullable_loop);
                self.engines.push(Regex::new(p, newline, icase));
                #[cfg(feature = "prof")]
                {
                    self.engines.last_mut().unwrap().prof.3 = key.0.clone();
                }
                self.engine_map.insert(key, self.engines.len() - 1);
                self.engines.len() - 1
            }
        };
        if needed_sub > 1 {
            if self.engines[idx].nsub < needed_sub - 1 {
                return Err(Bad(format!("invalid reference \\{} on 's' command's RHS", needed_sub - 1)));
            }
            if self.nullable[idx] {
                return refuse("groups of a regex in which a repetition can match the empty string or meets a word assertion, or that can end both past an assertion and without one");
            }
        }
        self.sites.push(Site { engine: Some(idx), no_sub: needed_sub == 0 });
        Ok(self.sites.len() - 1)
    }

    fn compile_address(&mut self, r: &mut Rd, ch: i32) -> Result<Option<Addr>, ParseError> {
        if ch == b'/' as i32 || ch == b'\\' as i32 {
            let mut ch = ch;
            if ch == b'\\' as i32 {
                ch = r.inchar();
            }
            let Some(b) = r.match_slash(ch, true) else { return bad("unterminated address regex") };
            let (mut icase, mut newline) = (false, false);
            loop {
                let ch = r.in_nonblank();
                if ch == b'I' as i32 {
                    icase = true;
                } else if ch == b'M' as i32 {
                    newline = true;
                } else {
                    r.savchar(ch);
                    let s = self.compile_regex(&b, icase, newline, 0)?;
                    return Ok(Some(Addr::Regex(s)));
                }
            }
        } else if ch >= b'0' as i32 && ch <= b'9' as i32 {
            let n = r.in_integer(ch);
            let ch = r.in_nonblank();
            if ch != b'~' as i32 {
                r.savchar(ch);
                return Ok(Some(Addr::Num(n)));
            }
            let c2 = r.in_nonblank();
            let step = r.in_integer(c2);
            if step > 0 {
                return Ok(Some(Addr::NumMod(n, step)));
            }
            Ok(Some(Addr::Num(n)))
        } else if ch == b'+' as i32 || ch == b'~' as i32 {
            let c2 = r.in_nonblank();
            let step = r.in_integer(c2);
            if step == 0 {
                Ok(Some(Addr::Null))
            } else if ch == b'+' as i32 {
                Ok(Some(Addr::Step(step)))
            } else {
                Ok(Some(Addr::StepMod(step)))
            }
        } else if ch == b'$' as i32 {
            Ok(Some(Addr::Last))
        } else {
            Ok(None)
        }
    }

    fn wfile(&mut self, r: &mut Rd) -> Result<usize, ParseError> {
        let name = r.read_filename();
        if name.is_empty() {
            return bad("missing filename in r/R/w/W commands");
        }
        if name == b"/dev/stdin" {
            return refuse("w /dev/stdin");
        }
        if let Some(i) = self.wfiles.iter().position(|n| *n == name) {
            return Ok(i);
        }
        self.wfiles.push(name);
        Ok(self.wfiles.len() - 1)
    }

    fn read_text(&mut self, r: &mut Rd, leadin: i32) -> Result<Option<Vec<u8>>, ParseError> {
        if leadin == EOF {
            return Ok(None);
        }
        let mut t = Vec::new();
        if leadin != b'\n' as i32 {
            t.push(leadin as u8);
        }
        let mut ch = r.inchar();
        while ch != EOF && ch != b'\n' as i32 {
            if ch == b'\\' as i32 {
                ch = r.inchar();
                if ch != EOF {
                    t.push(b'\\');
                }
            }
            if ch == EOF {
                return refuse("text of a, i or c ending in a backslash at the end of the script");
            }
            t.push(ch as u8);
            ch = r.inchar();
        }
        t.push(b'\n');
        Ok(Some(normalize_text(&t, Text::Buffer)?))
    }

    fn setup_replacement(&mut self, text: &[u8]) -> Result<(Vec<Rep>, usize), ParseError> {
        let base = normalize_text(text, Text::Replacement)?;
        let mut rep = Vec::new();
        let mut lit = Vec::new();
        let mut max_id = 0;
        let mut p = 0;
        while p < base.len() {
            let n = memchr::memchr2(b'\\', b'&', &base[p..]).unwrap_or(base.len() - p);
            lit.extend_from_slice(&base[p..p + n]);
            p += n;
            if p == base.len() {
                break;
            }
            let c = base[p];
            if c == b'\\' {
                p += 1;
                if p == base.len() {
                    lit.push(b'\\');
                    break;
                }
                match base[p] {
                    d @ b'0'..=b'9' => {
                        if !lit.is_empty() {
                            rep.push(Rep::Lit(std::mem::take(&mut lit)));
                        }
                        let id = (d - b'0') as usize;
                        max_id = max_id.max(id);
                        rep.push(Rep::Group(id));
                    }
                    b'L' | b'U' | b'E' | b'l' | b'u' => return refuse("case conversion in the replacement (\\L \\U \\l \\u \\E)"),
                    x => lit.push(x),
                }
            } else if c == b'&' {
                if !lit.is_empty() {
                    rep.push(Rep::Lit(std::mem::take(&mut lit)));
                }
                rep.push(Rep::Group(0));
            } else {
                lit.push(c);
            }
            p += 1;
        }
        if !lit.is_empty() {
            rep.push(Rep::Lit(lit));
        }
        Ok((rep, max_id))
    }

    /// One script chunk (an -e string or an -f file).  Chunks are separate
    /// in GNU sed; only the text of a/i/c runs on into the next one.
    pub fn parse_all(&mut self, chunks: &[Vec<u8>]) -> Result<bool, ParseError> {
        let mut quiet = false;
        if let Some(f) = chunks.first() {
            if f.starts_with(b"#n") {
                quiet = true;
            }
        }
        let mut all = Vec::new();
        for c in chunks {
            all.extend_from_slice(c);
            if !c.ends_with(b"\n") {
                all.push(b'\n');
            }
        }
        // a chunk that ends inside an s or y command is an error in GNU sed
        // too, because the joining newline ends it the same way
        #[cfg(feature = "prof")]
        {
            self.src.0 = all.clone();
        }
        let mut r = Rd { d: &all, p: 0 };
        self.program(&mut r)?;
        Ok(quiet)
    }

    fn program(&mut self, r: &mut Rd) -> Result<(), ParseError> {
        loop {
            let mut ch;
            loop {
                ch = r.inchar();
                if !(ch == b';' as i32 || (ch >= 0 && (ch as u8 == b' ' || (9..=13).contains(&(ch as u8))))) {
                    break;
                }
            }
            if ch == EOF {
                break;
            }
            #[cfg(feature = "prof")]
            let start = r.p - 1;
            let mut a1 = None;
            let mut a2 = None;
            if let Some(a) = self.compile_address(r, ch)? {
                if matches!(a, Addr::Step(_) | Addr::StepMod(_)) {
                    return bad("invalid usage of +N or ~N as first address");
                }
                // (GNU lets a first address ~0/+0 through as "null"; it then matches every line)
                a1 = Some(a);
                ch = r.in_nonblank();
                if ch == b',' as i32 {
                    let c2 = r.in_nonblank();
                    match self.compile_address(r, c2)? {
                        Some(a) => a2 = Some(a),
                        None => return bad("unexpected ','"),
                    }
                    ch = r.in_nonblank();
                }
                if matches!(a1, Some(Addr::Num(0))) && ((a2.is_none() && ch != b'r' as i32) || (a2.is_some() && !matches!(a2, Some(Addr::Regex(_))))) {
                    return bad("invalid usage of line address 0");
                }
            }
            let mut bang = false;
            if ch == b'!' as i32 {
                bang = true;
                ch = r.in_nonblank();
                if ch == b'!' as i32 {
                    return bad("multiple '!'s");
                }
            }
            if ch == EOF {
                return bad("missing command");
            }
            let idx = self.cmds.len();
            let kind = match ch as u8 {
                b'#' => {
                    if a1.is_some() {
                        return bad("comments don't accept any addresses");
                    }
                    let mut c = r.inchar();
                    while c != EOF && c != b'\n' as i32 {
                        c = r.inchar();
                    }
                    continue;
                }
                b'v' => {
                    let l = r.read_label();
                    if !l.is_empty() {
                        return refuse("v with a version");
                    }
                    continue;
                }
                b'{' => {
                    self.blocks.push(idx);
                    bang = !bang;
                    Kind::Block(0)
                }
                b'}' => {
                    let Some(b) = self.blocks.pop() else { return bad("unexpected '}'") };
                    if a1.is_some() {
                        return bad("'}' doesn't want any addresses");
                    }
                    r.read_end_of_cmd()?;
                    self.cmds[b].kind = Kind::Block(idx);
                    Kind::EndBlock
                }
                b'e' => return refuse("the e command"),
                b'R' => return refuse("the R command"),
                c @ (b'a' | b'i' | b'c') => {
                    let mut ch = r.in_nonblank();
                    if ch == EOF {
                        return bad("expected \\ after 'a', 'c' or 'i'");
                    }
                    if ch == b'\\' as i32 {
                        ch = r.inchar();
                    } else {
                        r.savchar(ch);
                        ch = b'\n' as i32;
                    }
                    let t = self.read_text(r, ch)?;
                    match c {
                        b'a' => Kind::A(t),
                        b'i' => Kind::I(t),
                        _ => Kind::C(t),
                    }
                }
                b':' => {
                    if a1.is_some() {
                        return bad(": doesn't want any addresses");
                    }
                    let l = r.read_label();
                    if l.is_empty() {
                        return bad("\":\" lacks a label");
                    }
                    self.labels.push((l, idx));
                    Kind::Label
                }
                c @ (b'T' | b'b' | b't') => {
                    let l = r.read_label();
                    self.jumps.push(Jump { cmd: idx, name: l });
                    match c {
                        b'T' => Kind::TT(0),
                        b'b' => Kind::B(0),
                        _ => Kind::T(0),
                    }
                }
                c @ (b'Q' | b'q' | b'l') => {
                    if c != b'l' && a2.is_some() {
                        return bad("command only uses one address");
                    }
                    let ch = r.in_nonblank();
                    let arg: i64 = if ch >= b'0' as i32 && ch <= b'9' as i32 {
                        r.in_integer(ch) as i64
                    } else {
                        r.savchar(ch);
                        -1
                    };
                    r.read_end_of_cmd()?;
                    let code = arg.clamp(0, i32::MAX as i64) as i32;
                    match c {
                        b'Q' => Kind::QQ(code),
                        b'q' => Kind::Q(code),
                        _ => Kind::L(arg),
                    }
                }
                c @ (b'=' | b'd' | b'D' | b'F' | b'g' | b'G' | b'h' | b'H' | b'n' | b'N' | b'p' | b'P' | b'z' | b'x') => {
                    r.read_end_of_cmd()?;
                    match c {
                        b'=' => Kind::Eq,
                        b'd' => Kind::D,
                        b'D' => Kind::DD,
                        b'F' => Kind::F,
                        b'g' => Kind::G,
                        b'G' => Kind::GG,
                        b'h' => Kind::H,
                        b'H' => Kind::HH,
                        b'n' => Kind::N,
                        b'N' => Kind::NN,
                        b'p' => Kind::P,
                        b'P' => Kind::PP,
                        b'z' => Kind::Z,
                        _ => Kind::X,
                    }
                }
                b'r' => {
                    let name = r.read_filename();
                    if name.is_empty() {
                        return bad("missing filename in r/R/w/W commands");
                    }
                    if name == b"/dev/stdin" {
                        return refuse("r /dev/stdin");
                    }
                    let prepend = matches!(a1, Some(Addr::Num(0))) && a2.is_none();
                    if prepend {
                        a1 = Some(Addr::Num(1));
                    }
                    Kind::R(name, !prepend)
                }
                b'w' => Kind::W(self.wfile(r)?),
                b'W' => Kind::WW(self.wfile(r)?),
                b's' => {
                    let slash = r.inchar();
                    let Some(b) = r.match_slash(slash, true) else { return bad("unterminated 's' command") };
                    let Some(b2) = r.match_slash(slash, false) else { return bad("unterminated 's' command") };
                    let (rep, max_id) = self.setup_replacement(&b2)?;
                    let mut s = Subst { site: 0, rep, max_id, global: false, print: false, numb: 0, outf: None, fuse: 0, asked: 0 };
                    let (mut icase, mut newline) = (false, false);
                    loop {
                        let ch = r.in_nonblank();
                        if ch == EOF || ch == b'\n' as i32 || ch == b';' as i32 {
                            break;
                        }
                        match ch as u8 {
                            b'i' | b'I' => icase = true,
                            b'm' | b'M' => newline = true,
                            b'e' => return refuse("the e flag of s"),
                            b'p' => {
                                if s.print {
                                    return bad("multiple 'p' options to 's' command");
                                }
                                s.print = true;
                            }
                            b'g' => {
                                if s.global {
                                    return bad("multiple 'g' options to 's' command");
                                }
                                s.global = true;
                            }
                            b'w' => {
                                s.outf = Some(self.wfile(r)?);
                                break;
                            }
                            b'0'..=b'9' => {
                                if s.numb != 0 {
                                    return bad("multiple number options to 's' command");
                                }
                                s.numb = r.in_integer(ch);
                                if s.numb == 0 {
                                    return bad("number option to 's' command may not be zero");
                                }
                            }
                            b'}' | b'#' => {
                                r.savchar(ch);
                                break;
                            }
                            b'\r' => {
                                if r.inchar() == b'\n' as i32 {
                                    break;
                                }
                                return bad("unknown option to 's'");
                            }
                            _ => return bad("unknown option to 's'"),
                        }
                    }
                    s.site = self.compile_regex(&b, icase, newline, s.max_id + 1)?;
                    Kind::S(Box::new(s))
                }
                b'y' => {
                    let slash = r.inchar();
                    let Some(b) = r.match_slash(slash, false) else { return bad("unterminated 'y' command") };
                    let src = normalize_text(&b, Text::Buffer)?;
                    let Some(b2) = r.match_slash(slash, false) else { return bad("unterminated 'y' command") };
                    let dst = normalize_text(&b2, Text::Buffer)?;
                    if src.len() != dst.len() {
                        return bad("'y' command strings have different lengths");
                    }
                    let mut t = [0u8; 256];
                    for i in 0..256 {
                        t[i] = i as u8;
                    }
                    for (s, d) in src.iter().zip(dst.iter()) {
                        t[*s as usize] = *d;
                    }
                    r.read_end_of_cmd()?;
                    Kind::Y(Box::new(t))
                }
                c => return Err(Bad(format!("unknown command: '{}'", c as char))),
            };
            self.cmds.push(Cmd { a1, a2, bang, implied: false, kind });
            #[cfg(feature = "prof")]
            self.src.1.push((start as u32, std::cmp::min(r.p, r.d.len()) as u32));
        }
        Ok(())
    }

    pub fn finish(mut self, quiet: bool) -> Result<Script, ParseError> {
        if !self.blocks.is_empty() {
            return bad("unmatched '{'");
        }
        let n = self.cmds.len();
        for j in &self.jumps {
            let target = if j.name.is_empty() {
                n
            } else {
                match self.labels.iter().rev().find(|(l, _)| *l == j.name) {
                    Some((_, i)) => *i,
                    None => return Err(Bad(format!("can't find label for jump to '{}'", String::from_utf8_lossy(&j.name)))),
                }
            };
            let k = &mut self.cmds[j.cmd].kind;
            *k = match k {
                Kind::B(_) => Kind::B(target),
                Kind::T(_) => Kind::T(target),
                _ => Kind::TT(target),
            };
        }
        if self.empty_with_groups && self.engines.iter().zip(self.nullable.iter()).any(|(e, n)| *n && e.nsub > 0) {
            return refuse("s//../ with groups in a script that has a regex whose repetition can match the empty string");
        }
        // An address that the regex of its own `s` implies need not be
        // asked: where the `s` matches the address would have, and where
        // the `s` does not match the command does nothing either way.
        // What the address leaves behind besides is the "last regex",
        // which an empty regex reads: so only where no empty regex can be
        // come to from the command before another regex has been asked
        // (`last_unread`).  Whether it is asked all the same is the
        // interpreter's to say, by what asking has told (`Exec::implied`).
        if !no_implied() {
            let any_empty = self.sites.iter().any(|s| s.engine.is_none());
            for pc in 0..self.cmds.len() {
                let c = &self.cmds[pc];
                if c.bang || c.a2.is_some() {
                    continue;
                }
                if let (Some(Addr::Regex(a)), Kind::S(sub)) = (&c.a1, &c.kind) {
                    let (ea, es) = match (self.sites[*a].engine, self.sites[sub.site].engine) {
                        (Some(x), Some(y)) => (x, y),
                        _ => continue,
                    };
                    if (ea == es || self.engines[es].implies(&self.engines[ea])) && (!any_empty || last_unread(&self.cmds, &self.sites, pc + 1)) {
                        self.cmds[pc].implied = true;
                    }
                }
            }
        }
        #[cfg(feature = "icnt")]
        let texts = {
            let mut v: Vec<_> = self.engine_map.iter().map(|(k, &i)| (i, k.0.clone(), k.1, k.2)).collect();
            v.sort();
            v
        };
        Ok(Script {
            #[cfg(feature = "icnt")]
            texts,
            #[cfg(feature = "prof")]
            src: self.src,
            cmds: self.cmds, sites: self.sites, engines: self.engines, wfiles: self.wfiles, quiet })
    }
}

/// Is the "last regex" as it stands when execution comes to `from` read by
/// nobody: on every way from there, is a regex that is not empty asked
/// before an empty one is met?  The ways are followed command by command
/// (both sides of every jump and block; from any other command to the next
/// and to the first of the script, where a new cycle or a `D` begins), to
/// the first command that always asks a regex of its own.  A command
/// that asks one only sometimes (a range, an `s` behind a line number) is
/// passed as if it asked none.  false also when the ways are too many.
fn last_unread(cmds: &[Cmd], sites: &[Site], from: usize) -> bool {
    let n = cmds.len();
    let empty = |s: usize| sites[s].engine.is_none();
    let mut seen = std::collections::HashSet::new();
    let mut todo = vec![if from >= n { 0 } else { from }];
    while let Some(pc) = todo.pop() {
        if !seen.insert(pc) {
            continue;
        }
        if seen.len() > LAST_WAYS {
            return false;
        }
        let c = &cmds[pc];
        let addr = |a: &Option<Addr>| match a {
            Some(Addr::Regex(s)) => Some(*s),
            _ => None,
        };
        if let (Some(s), None) = (addr(&c.a1), &c.a2) {
            if empty(s) {
                return false;
            }
            continue;
        }
        if addr(&c.a1).map_or(false, empty) || addr(&c.a2).map_or(false, empty) {
            return false;
        }
        if let Kind::S(sub) = &c.kind {
            if empty(sub.site) {
                return false;
            }
            if c.a1.is_none() {
                continue;
            }
        }
        let next = if pc + 1 >= n { 0 } else { pc + 1 };
        todo.push(next);
        match &c.kind {
            Kind::Block(j) | Kind::B(j) | Kind::T(j) | Kind::TT(j) => todo.push(if *j >= n { 0 } else { *j }),
            Kind::EndBlock | Kind::Label => {}
            _ => todo.push(0),
        }
    }
    true
}
/// The commands `last_unread` looks at before it says "not known".
const LAST_WAYS: usize = 4096;

/// (a debug or measuring run: SEDES_IMPLIED=0 keeps every address)
fn no_implied() -> bool {
    std::env::var("SEDES_IMPLIED").map_or(false, |v| v == "0")
}

/// profile: time by part of the parse (regexes compiled, of that parsed)
#[cfg(feature = "prof")]
pub static mut PROF_T: [u64; 4] = [0; 4];
#[cfg(feature = "prof")]
struct ProfT(usize, std::time::Instant);
#[cfg(feature = "prof")]
impl Drop for ProfT {
    fn drop(&mut self) {
        unsafe { PROF_T[self.0] += self.1.elapsed().as_nanos() as u64 }
    }
}
