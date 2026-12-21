use flate2::read::ZlibDecoder;
use std::{
    collections::{BTreeMap, HashSet},
    io::Read,
};
use wasm_minimal_protocol::*;
initiate_protocol!();
type R<T> = Result<T, String>;
const LIMIT: usize = 64 * 1024 * 1024;
fn err(s: &str) -> String {
    format!("PDF: {s}")
}
#[derive(Clone, Debug)]
enum V {
    Num(u64),
    Name(Vec<u8>),
    Ref(u64, u64),
    Arr(Vec<V>),
    Dict(BTreeMap<Vec<u8>, V>),
    Other,
}
impl V {
    fn get(&self, k: &[u8]) -> Option<&V> {
        if let V::Dict(d) = self {
            d.get(k)
        } else {
            None
        }
    }
    fn num(&self) -> R<u64> {
        if let V::Num(n) = self {
            Ok(*n)
        } else {
            Err(err("expected integer"))
        }
    }
    fn name(&self, n: &[u8]) -> bool {
        matches!(self,V::Name(x) if x==n)
    }
    fn reference(&self) -> R<(u64, u64)> {
        if let V::Ref(n, g) = self {
            Ok((*n, *g))
        } else {
            Err(err("expected indirect reference"))
        }
    }
    fn array(&self) -> R<&[V]> {
        if let V::Arr(a) = self {
            Ok(a)
        } else {
            Err(err("expected array"))
        }
    }
    fn field(&self, k: &[u8]) -> R<&V> {
        self.get(k)
            .ok_or_else(|| err(&format!("missing /{}", String::from_utf8_lossy(k))))
    }
}
fn ws(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
fn delim(c: u8) -> bool {
    ws(c) || b"()<>[]{}/%".contains(&c)
}
struct P<'a> {
    d: &'a [u8],
    i: usize,
}
impl<'a> P<'a> {
    fn new(d: &'a [u8], i: usize) -> Self {
        Self { d, i }
    }
    fn skip(&mut self) {
        while let Some(&c) = self.d.get(self.i) {
            if ws(c) {
                self.i += 1;
            } else if c == b'%' {
                while self.i < self.d.len() && !matches!(self.d[self.i], 10 | 13) {
                    self.i += 1;
                }
            } else {
                break;
            }
        }
    }
    fn at(&mut self, s: &[u8]) -> bool {
        self.skip();
        self.d.get(self.i..).is_some_and(|d| d.starts_with(s))
    }
    fn take(&mut self, s: &[u8]) -> R<()> {
        if self.at(s) {
            self.i += s.len();
            Ok(())
        } else {
            Err(err("unexpected syntax"))
        }
    }
    fn word(&mut self) -> R<&'a [u8]> {
        self.skip();
        let a = self.i;
        while self.d.get(self.i).is_some_and(|&c| !delim(c)) {
            self.i += 1;
        }
        if a == self.i {
            Err(err("expected token"))
        } else {
            Ok(&self.d[a..self.i])
        }
    }
    fn uint(&mut self) -> R<u64> {
        let t = self.word()?;
        std::str::from_utf8(t)
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| err("invalid integer"))
    }
    fn value(&mut self, depth: u32) -> R<V> {
        if depth > 64 {
            return Err(err("object nesting too deep"));
        }
        self.skip();
        match self
            .d
            .get(self.i)
            .copied()
            .ok_or_else(|| err("unexpected end of file"))?
        {
            b'<' if self.at(b"<<") => {
                self.i += 2;
                let mut d = BTreeMap::new();
                while !self.at(b">>") {
                    let V::Name(k) = self.value(depth + 1)? else {
                        return Err(err("invalid dictionary key"));
                    };
                    d.insert(k, self.value(depth + 1)?);
                }
                self.i += 2;
                Ok(V::Dict(d))
            }
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                while !self.at(b"]") {
                    a.push(self.value(depth + 1)?);
                }
                self.i += 1;
                Ok(V::Arr(a))
            }
            b'/' => {
                self.i += 1;
                let a = self.i;
                while self.d.get(self.i).is_some_and(|&c| !delim(c)) {
                    self.i += 1;
                }
                let mut n = Vec::new();
                let mut j = a;
                while j < self.i {
                    if self.d[j] == b'#' && j + 2 < self.i {
                        if let Ok(s) = std::str::from_utf8(&self.d[j + 1..j + 3]) {
                            if let Ok(v) = u8::from_str_radix(s, 16) {
                                n.push(v);
                                j += 3;
                                continue;
                            }
                        }
                    }
                    n.push(self.d[j]);
                    j += 1;
                }
                Ok(V::Name(n))
            }
            b'(' => {
                self.i += 1;
                let mut level = 1usize;
                while let Some(&c) = self.d.get(self.i) {
                    self.i += 1;
                    match c {
                        b'\\' => {
                            self.i = (self.i + 1).min(self.d.len());
                        }
                        b'(' => level += 1,
                        b')' => {
                            level -= 1;
                            if level == 0 {
                                return Ok(V::Other);
                            }
                        }
                        _ => {}
                    }
                }
                Err(err("unterminated string"))
            }
            b'<' => {
                self.i += 1;
                while let Some(&c) = self.d.get(self.i) {
                    self.i += 1;
                    if c == b'>' {
                        return Ok(V::Other);
                    }
                }
                Err(err("unterminated hex string"))
            }
            _ => {
                let t = self.word()?;
                if let Some(n) = std::str::from_utf8(t)
                    .ok()
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    let save = self.i;
                    if let Ok(g) = self.uint() {
                        if self.word().ok() == Some(b"R") {
                            return Ok(V::Ref(n, g));
                        }
                    }
                    self.i = save;
                    Ok(V::Num(n))
                } else {
                    Ok(V::Other)
                }
            }
        }
    }
}
fn as_usize(n: u64) -> R<usize> {
    usize::try_from(n).map_err(|_| err("integer out of bounds"))
}
fn indirect(data: &[u8], off: usize) -> R<(u64, u64, V, usize)> {
    let mut p = P::new(data, off);
    let n = p.uint()?;
    let g = p.uint()?;
    p.take(b"obj")?;
    let v = p.value(0)?;
    Ok((n, g, v, p.i))
}
fn opt_num(v: &V, k: &[u8], d: u64) -> R<u64> {
    v.get(k).map(V::num).unwrap_or(Ok(d))
}
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (a as i32, b as i32, c as i32);
    let p = a + b - c;
    let (x, y, z) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
    if x <= y && x <= z {
        a as u8
    } else if y <= z {
        b as u8
    } else {
        c as u8
    }
}
fn predict(raw: Vec<u8>, par: Option<&V>) -> R<Vec<u8>> {
    let Some(p) = par else { return Ok(raw) };
    let pred = opt_num(p, b"Predictor", 1)?;
    if pred == 1 {
        return Ok(raw);
    }
    let cols = as_usize(opt_num(p, b"Columns", 1)?)?;
    let colors = as_usize(opt_num(p, b"Colors", 1)?)?;
    let bits = opt_num(p, b"BitsPerComponent", 8)?;
    if bits != 8 || cols == 0 || colors == 0 {
        return Err(err("unsupported predictor parameters"));
    }
    let row = cols
        .checked_mul(colors)
        .filter(|&n| n <= LIMIT)
        .ok_or_else(|| err("predictor row too large"))?;
    if pred == 2 {
        if raw.len() % row != 0 {
            return Err(err("invalid TIFF predictor data"));
        }
        let mut out = raw;
        for r in out.chunks_mut(row) {
            for i in colors..row {
                r[i] = r[i].wrapping_add(r[i - colors]);
            }
        }
        return Ok(out);
    }
    if !(10..=15).contains(&pred) || raw.len() % (row + 1) != 0 {
        return Err(err("unsupported or malformed PNG predictor"));
    }
    let mut out = Vec::with_capacity(raw.len());
    let mut prev = vec![0u8; row];
    for r in raw.chunks_exact(row + 1) {
        let f = r[0];
        if f > 4 {
            return Err(err("invalid PNG filter"));
        }
        let mut cur = vec![0; row];
        for i in 0..row {
            let a = if i >= colors { cur[i - colors] } else { 0 };
            let b = prev[i];
            let c = if i >= colors { prev[i - colors] } else { 0 };
            let x = match f {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                _ => paeth(a, b, c),
            };
            cur[i] = r[i + 1].wrapping_add(x);
        }
        out.extend_from_slice(&cur);
        prev = cur;
    }
    Ok(out)
}
fn stream(data: &[u8], p: usize, v: &V, len: usize) -> R<Vec<u8>> {
    let mut p = P::new(data, p);
    p.take(b"stream")?;
    if data.get(p.i) == Some(&13) {
        p.i += 1;
        if data.get(p.i) == Some(&10) {
            p.i += 1;
        }
    } else if data.get(p.i) == Some(&10) {
        p.i += 1;
    } else {
        return Err(err("missing stream line ending"));
    }
    let raw = data
        .get(
            p.i..p
                .i
                .checked_add(len)
                .ok_or_else(|| err("stream length overflow"))?,
        )
        .ok_or_else(|| err("stream out of bounds"))?;
    let mut out = raw.to_vec();
    let filters = match v.get(b"Filter") {
        None => return Ok(out),
        Some(V::Arr(a)) => a.clone(),
        Some(x) => vec![x.clone()],
    };
    for (i, f) in filters.iter().enumerate() {
        if !f.name(b"FlateDecode") && !f.name(b"Fl") {
            return Err(err("only FlateDecode is supported for structural streams"));
        }
        let mut decoded = Vec::new();
        ZlibDecoder::new(out.as_slice())
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut decoded)
            .map_err(|_| err("invalid Flate stream"))?;
        if decoded.len() > LIMIT {
            return Err(err("decompressed stream too large"));
        }
        let par = match v.get(b"DecodeParms") {
            Some(V::Arr(a)) => a.get(i),
            Some(x) if i == 0 => Some(x),
            _ => None,
        };
        out = predict(decoded, par)?;
    }
    Ok(out)
}
#[derive(Clone, Copy)]
enum X {
    Free,
    Offset(usize, u64),
    Compressed(u64, usize),
}
struct Pdf<'a> {
    d: &'a [u8],
    x: BTreeMap<u64, X>,
    root: Option<(u64, u64)>,
    seen: HashSet<usize>,
    encrypted: bool,
}
impl<'a> Pdf<'a> {
    fn new(d: &'a [u8]) -> R<Self> {
        if !d
            .get(..d.len().min(1024))
            .is_some_and(|s| s.windows(5).any(|w| w == b"%PDF-"))
        {
            return Err(err("not a PDF file"));
        }
        let pos = d
            .windows(9)
            .rposition(|w| w == b"startxref")
            .ok_or_else(|| err("missing startxref"))?;
        let offset = as_usize(P::new(d, pos + 9).uint()?)?;
        let mut s = Self {
            d,
            x: BTreeMap::new(),
            root: None,
            seen: HashSet::new(),
            encrypted: false,
        };
        s.xref(offset, 0)?;
        Ok(s)
    }
    fn add_trailer(&mut self, v: &V) -> R<()> {
        if self.root.is_none() {
            if let Some(r) = v.get(b"Root") {
                self.root = Some(r.reference()?);
            }
        }
        if v.get(b"Encrypt").is_some() {
            self.encrypted = true;
        }
        Ok(())
    }
    fn xref(&mut self, off: usize, depth: u32) -> R<()> {
        if depth > 128 {
            return Err(err("too many incremental revisions"));
        }
        if !self.seen.insert(off) {
            return Ok(());
        }
        let mut p = P::new(self.d, off);
        if p.at(b"xref") {
            p.take(b"xref")?;
            let mut local = BTreeMap::new();
            while !p.at(b"trailer") {
                let first = p.uint()?;
                let count = p.uint()?;
                if count > self.d.len() as u64 {
                    return Err(err("invalid xref count"));
                }
                for i in 0..count {
                    let f = p.uint()?;
                    let g = p.uint()?;
                    let t = p.word()?;
                    let n = first
                        .checked_add(i)
                        .ok_or_else(|| err("xref index overflow"))?;
                    local.insert(
                        n,
                        match t {
                            b"n" => X::Offset(as_usize(f)?, g),
                            b"f" => X::Free,
                            _ => return Err(err("invalid xref entry")),
                        },
                    );
                }
            }
            p.take(b"trailer")?;
            let v = p.value(0)?;
            self.add_trailer(&v)?;
            // A hybrid xref stream supplements (and overrides) entries in this revision.
            if let Some(h) = v.get(b"XRefStm") {
                let (_, _, hv, hp) = indirect(self.d, as_usize(h.num()?)?)?;
                for (n, x) in self.xstream(&hv, hp)? {
                    local.insert(n, x);
                }
            }
            for (n, x) in local {
                self.x.entry(n).or_insert(x);
            }
            if let Some(prev) = v.get(b"Prev") {
                self.xref(as_usize(prev.num()?)?, depth + 1)?;
            }
        } else {
            let (_, _, v, p) = indirect(self.d, off)?;
            self.add_trailer(&v)?;
            for (n, x) in self.xstream(&v, p)? {
                self.x.entry(n).or_insert(x);
            }
            if let Some(prev) = v.get(b"Prev") {
                self.xref(as_usize(prev.num()?)?, depth + 1)?;
            }
        }
        Ok(())
    }
    fn xstream(&self, v: &V, p: usize) -> R<BTreeMap<u64, X>> {
        if !v.field(b"Type")?.name(b"XRef") {
            return Err(err("not an xref stream"));
        }
        let w = v.field(b"W")?.array()?;
        if w.len() != 3 {
            return Err(err("invalid xref widths"));
        }
        let w: Vec<usize> = w.iter().map(|x| as_usize(x.num()?)).collect::<R<_>>()?;
        if w.iter().any(|&a| a > 8) || w.iter().sum::<usize>() == 0 {
            return Err(err("invalid xref widths"));
        }
        let raw = stream(self.d, p, v, as_usize(v.field(b"Length")?.num()?)?)?;
        let ix = if let Some(a) = v.get(b"Index") {
            a.array()?.iter().map(V::num).collect::<R<Vec<_>>>()?
        } else {
            vec![0, v.field(b"Size")?.num()?]
        };
        if ix.len() % 2 != 0 {
            return Err(err("invalid xref index"));
        }
        let width = w.iter().sum::<usize>();
        let mut pos = 0;
        let mut map = BTreeMap::new();
        for pair in ix.chunks_exact(2) {
            if pair[1] > raw.len() as u64 / width as u64 {
                return Err(err("truncated xref stream"));
            }
            for j in 0..pair[1] {
                let row = raw
                    .get(pos..pos + width)
                    .ok_or_else(|| err("truncated xref stream"))?;
                pos += width;
                let mut a = 0;
                let mut nums = [0u64; 3];
                for k in 0..3 {
                    for &b in &row[a..a + w[k]] {
                        nums[k] = (nums[k] << 8) | b as u64;
                    }
                    a += w[k];
                }
                if w[0] == 0 {
                    nums[0] = 1;
                }
                let x = match nums[0] {
                    0 => X::Free,
                    1 => X::Offset(as_usize(nums[1])?, nums[2]),
                    2 => X::Compressed(nums[1], as_usize(nums[2])?),
                    _ => X::Free,
                };
                map.insert(
                    pair[0]
                        .checked_add(j)
                        .ok_or_else(|| err("xref index overflow"))?,
                    x,
                );
            }
        }
        Ok(map)
    }
    fn object(&self, r: (u64, u64), depth: u32) -> R<V> {
        if depth > 32 {
            return Err(err("reference cycle"));
        }
        match self.x.get(&r.0).copied() {
            Some(X::Offset(off, g)) if g == r.1 => {
                let (n, g, v, _) = indirect(self.d, off)?;
                if (n, g) != r {
                    return Err(err("xref object mismatch"));
                }
                Ok(v)
            }
            Some(X::Compressed(container, index)) if r.1 == 0 => {
                let Some(X::Offset(off, g)) = self.x.get(&container).copied() else {
                    return Err(err("missing object stream"));
                };
                let (n, gen, v, p) = indirect(self.d, off)?;
                if (n, gen) != (container, g) || !v.field(b"Type")?.name(b"ObjStm") {
                    return Err(err("invalid object stream"));
                }
                let len = match v.field(b"Length")? {
                    V::Ref(a, b) => self.object((*a, *b), depth + 1)?.num()?,
                    x => x.num()?,
                };
                let raw = stream(self.d, p, &v, as_usize(len)?)?;
                let count = as_usize(v.field(b"N")?.num()?)?;
                let first = as_usize(v.field(b"First")?.num()?)?;
                if index >= count || first > raw.len() || count > first {
                    return Err(err("invalid object stream index"));
                }
                let mut q = P::new(&raw[..first], 0);
                for i in 0..=index {
                    let number = q.uint()?;
                    let o = as_usize(q.uint()?)?;
                    if i == index {
                        if number != r.0 {
                            return Err(err("object stream number mismatch"));
                        }
                        return P::new(
                            &raw,
                            first
                                .checked_add(o)
                                .ok_or_else(|| err("object offset overflow"))?,
                        )
                        .value(0);
                    }
                }
                Err(err("missing compressed object"))
            }
            _ => Err(err("missing or deleted PDF object")),
        }
    }
    fn resolve(&self, v: &V, depth: u32) -> R<V> {
        if depth > 32 {
            return Err(err("reference cycle"));
        }
        if let V::Ref(a, b) = v {
            let x = self.object((*a, *b), depth)?;
            self.resolve(&x, depth + 1)
        } else {
            Ok(v.clone())
        }
    }
    fn count(&self) -> R<u64> {
        if self.encrypted {
            return Err(err("encrypted PDFs are not supported"));
        }
        let root = self.root.ok_or_else(|| err("missing catalog"))?;
        let catalog = self.object(root, 0)?;
        let pages = self.resolve(catalog.field(b"Pages")?, 0)?;
        if !pages.field(b"Type")?.name(b"Pages") {
            return Err(err("invalid root page tree"));
        }
        let count = self.resolve(pages.field(b"Count")?, 0)?.num()?;
        if count == 0 || count > i64::MAX as u64 {
            return Err(err("invalid page count"));
        }
        Ok(count)
    }
}
/// Return the root page-tree /Count as an ASCII decimal integer.
#[wasm_func]
pub fn page_count(data: &[u8]) -> R<Vec<u8>> {
    Ok(Pdf::new(data)?.count()?.to_string().into_bytes())
}
