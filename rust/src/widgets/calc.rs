//! Калькулятор: считает десятичными числами, 28 знаков (0,1 + 0,2 = 0,3).
use super::*;
use crate::paint::*;
const KEYS: [&str; 20] = ["C", "±", "%", "÷", "7", "8", "9", "×", "4", "5", "6", "−", "1", "2", "3", "+", "0", ",", "⌫", "="];

/// Число m·10^e.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Dec { m: i128, e: i32 }
const TEN: i128 = 10;
const LIMB: i128 = TEN.pow(28);
fn len(m: i128) -> u32 { if m == 0 { 0 } else { m.unsigned_abs().ilog10() + 1 } }
fn drop_digits(m: i128, n: u32) -> i128 { // отбросить n цифр, округлив половину к чётному
    if n == 0 { return m; }
    if n > 37 { return 0; }
    let k = TEN.pow(n);
    let (q, r) = (m / k, (m % k).abs());
    let up = r * 2 > k || (r * 2 == k && q % 2 != 0);
    q + if up { m.signum() } else { 0 }
}
impl Dec {
    fn new(m: i128, e: i32) -> Dec {
        let n = len(m).saturating_sub(28);
        Dec { m: drop_digits(m, n), e: e + n as i32 }
    }
    fn parse(s: &str) -> Dec {
        let (a, b) = s.split_once('.').unwrap_or((s, ""));
        Dec { m: format!("{a}{b}").parse().unwrap_or(0), e: -(b.len() as i32) }
    }
    fn trim(mut self) -> Dec { if self.m == 0 { return Dec { m: 0, e: 0 }; } while self.m % 10 == 0 { self.m /= 10; self.e += 1; } self }
    fn add(self, b: Dec) -> Dec {
        if self.m == 0 { return b; }
        if b.m == 0 { return self; }
        let (hi, lo) = if self.e >= b.e { (self, b) } else { (b, self) };
        let d = (hi.e - lo.e) as u32;
        let up = d.min(37 - len(hi.m)); // сколько влезает
        Dec::new(hi.m * TEN.pow(up) + drop_digits(lo.m, d - up), hi.e - up as i32)
    }
    fn neg(self) -> Dec { Dec { m: -self.m, e: self.e } }
    fn mul(self, b: Dec) -> Dec {
        let (x, y, sign) = (self.m.abs(), b.m.abs(), self.m.signum() * b.m.signum());
        let h = TEN.pow(14);
        let (x1, x0, y1, y0) = (x / h, x % h, y / h, y % h);
        let mid = x1 * y0 + x0 * y1;
        let low = x0 * y0 + mid % h * h;
        let (hi, low) = (x1 * y1 + mid / h + low / LIMB, low % LIMB);
        let e = self.e + b.e;
        if hi == 0 { return Dec::new(sign * low, e); }
        let n = len(hi); // старшие 28 цифр + округление остатка
        let k = TEN.pow(n);
        let m = hi * TEN.pow(28 - n) + low / k;
        let (rest, half) = (low % k, k / 2);
        let m = if rest > half || (rest == half && m % 2 != 0) { m + 1 } else { m };
        Dec::new(sign * m, e + n as i32)
    }
    fn div(self, b: Dec) -> Option<Dec> {
        if b.m == 0 { return None; }
        let (x, y) = (self.m.abs(), b.m.abs());
        let (mut q, mut rem, mut e) = (x / y, x % y, self.e - b.e);
        while rem != 0 && len(q) < 29 { rem *= 10; q = q * 10 + rem / y; rem %= y; e -= 1; }
        Some(Dec::new(self.m.signum() * b.m.signum() * q, e))
    }
    /// Обычная запись без порядка.
    fn plain(self) -> String {
        let d = self.m.unsigned_abs().to_string();
        let s = if self.e >= 0 { if self.m == 0 { "0".into() } else { d + &"0".repeat(self.e as usize) } } else {
            let n = -self.e as usize;
            let d = if d.len() <= n { format!("{}{d}", "0".repeat(n + 1 - d.len())) } else { d };
            format!("{}.{}", &d[..d.len() - n], &d[d.len() - n..])
        };
        if self.m < 0 { format!("-{s}") } else { s }
    }
}
fn show(v: Dec, dec: &str, group: &str) -> String {
    let top = len(v.m) as i32 + v.e; // порядок старшей цифры + 1
    if v.m != 0 && (top > 15 || top < -8) {
        let n = len(v.m);
        let mut m = if n > 7 { drop_digits(v.m, n - 7) } else { v.m * TEN.pow(7 - n) };
        let mut e = top - 1;
        if len(m) > 7 { m /= 10; e += 1; }
        let d = m.abs().to_string();
        return format!("{}{}{dec}{}e{}{}", if m < 0 { "-" } else { "" }, &d[..1], &d[1..], if e < 0 { '-' } else { '+' }, e.abs());
    }
    let v = if v.e < -10 { Dec { m: drop_digits(v.m, (-10 - v.e) as u32), e: -10 } } else { v }.trim();
    let s = v.plain();
    let (sign, s) = s.strip_prefix('-').map(|s| ("-", s)).unwrap_or(("", &s));
    let (a, b) = s.split_once('.').unwrap_or((s, ""));
    format!("{sign}{}{}", thousands(a, group), if b.is_empty() { String::new() } else { format!("{dec}{b}") })
}
#[derive(Clone)]
struct Core { entry: String, acc: Option<Dec>, op: Option<char>, fresh: bool, error: bool, history: String, dec: &'static str, group: &'static str }
impl Core {
    fn new(en: bool) -> Core { let (dec, group) = if en { (".", ",") } else { (",", " ") }; Core { entry: "0".into(), acc: None, op: None, fresh: true, error: false, history: String::new(), dec, group } }
    fn s(&self, v: Dec) -> String { show(v, self.dec, self.group) }
    fn screen(&self) -> String {
        if self.fresh { return self.s(Dec::parse(&self.entry)); }
        let (a, b) = self.entry.split_once('.').map(|(a, b)| (a, Some(b))).unwrap_or((&self.entry, None));
        self.s(Dec::parse(if a.is_empty() { "0" } else { a })) + &b.map(|b| format!("{}{b}", self.dec)).unwrap_or_default()
    }
    fn put(&mut self, v: Option<Dec>) { match v { Some(v) if v.e.abs() < 4000 => self.entry = v.plain(), _ => { self.error = true; self.entry = "0".into(); } } }
    fn finish(&mut self) {
        let (Some(a), Some(op)) = (self.acc, self.op) else { return };
        let b = Dec::parse(&self.entry);
        self.put(match op { '÷' => a.div(b), '×' => Some(a.mul(b)), '−' => Some(a.add(b.neg())), _ => Some(a.add(b)) });
        self.acc = if self.error { None } else { Some(Dec::parse(&self.entry)) };
    }
    fn press(&mut self, key: &str) {
        if self.error && key != "C" { *self = Core::new(self.dec == "."); }
        match key {
            "C" => *self = Core::new(self.dec == "."),
            "," => if self.fresh { self.entry = "0.".into(); self.fresh = false; } else if !self.entry.contains('.') { self.entry.push('.'); },
            "⌫" => if !self.fresh { self.entry.pop(); if self.entry.is_empty() || self.entry == "-" { self.entry = "0".into(); } },
            "±" => if self.entry != "0" && self.entry != "0." { self.entry = match self.entry.strip_prefix('-') { Some(s) => s.into(), None => format!("-{}", self.entry) }; },
            "%" => {
                let v = Dec::parse(&self.entry);
                let h = Dec { m: 1, e: -2 };
                self.put(Some(match (self.acc, self.op) { (Some(a), Some('+' | '−')) => a.mul(v).mul(h), _ => v.mul(h) })); // 200 + 10% = 220
                self.fresh = true;
            }
            "=" => if let (Some(op), Some(a)) = (self.op, self.acc) {
                self.history = format!("{} {op} {} =", self.s(a), self.s(Dec::parse(&self.entry)));
                self.finish();
                self.op = None;
                self.fresh = true;
            },
            "÷" | "×" | "−" | "+" => {
                if self.op.is_some() && !self.fresh { self.finish(); } else if self.op.is_none() { self.acc = Some(Dec::parse(&self.entry)); }
                if let (false, Some(a)) = (self.error, self.acc) { self.op = key.chars().next(); self.fresh = true; self.history = format!("{} {key}", self.s(a)); }
            }
            d => if self.fresh || self.entry == "0" { self.entry = d.into(); self.fresh = false; } else if self.entry.chars().filter(|c| c.is_ascii_digit()).count() < 15 { self.entry.push_str(d); },
        }
    }
}
#[derive(Default)]
pub struct Calc { c: Option<Core> }
fn key_rect(i: usize) -> R { let (w, h) = (75.0, (326.0 - 72.0 - 32.0) / 5.0); r(14.0 + (i % 4) as f32 * (w + 8.0), 84.0 + (i / 4) as f32 * (h + 8.0), w, h) }
impl Calc { fn core(&mut self, st: &Store) -> &mut Core { self.c.get_or_insert_with(|| Core::new(st.lang() == "en")) } }
impl Widget for Calc {
    fn key(&self) -> &'static str { "calc" }
    fn title(&self) -> &'static str { "Калькулятор" }
    fn about(&self) -> &'static str { "Обычный калькулятор, можно с клавиатуры" }
    fn size(&self, _: &Store) -> (f32, f32) { grid(2, 2) }
    fn every(&self, _: &Store) -> Duration { Duration::from_secs(3600) }
    fn click(&mut self, at: (f32, f32), st: &mut Store) -> Hit {
        let Some(i) = (0..20).find(|i| key_rect(*i).has(at)) else { return Hit::No };
        self.core(st).press(KEYS[i]);
        Hit::Focus
    }
    fn key_char(&mut self, c: char, st: &mut Store) -> bool {
        let s = c.to_string();
        let k = match c { '+' => "+", '-' => "−", '*' => "×", '/' => "÷", '%' => "%", '=' | '\r' => "=", '\u{8}' => "⌫", '\u{1b}' => "C", ',' | '.' => ",", '0'..='9' => &s, _ => return false };
        self.core(st).press(k);
        true
    }
    fn key_down(&mut self, vk: u16, st: &mut Store) -> bool { if vk != 0x2E { return false; } self.core(st).press("C"); true }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let c = self.core(st).clone();
        p.text(r(18.0, 12.0, p.card.w - 36.0, 20.0), &c.history, p.dim, 13.0, Font::Ui, Al::Right);
        let v = if c.error { st.tr("Ошибка") } else { c.screen() };
        let n = v.chars().count();
        p.text(r(18.0, 30.0, p.card.w - 36.0, 48.0), &v, p.fg, if n <= 13 { 40.0 } else if n <= 18 { 30.0 } else { 22.0 }, Font::Num, Al::Right);
        for (i, k) in KEYS.iter().enumerate() {
            let q = key_rect(i);
            match *k {
                "=" => p.button(q, k, p.fg, Some(p.accent), 20.0, None),
                "÷" | "×" | "−" | "+" => p.button(q, k, p.fg, None, 20.0, Some(p.accent)),
                "C" | "±" | "%" | "⌫" => p.button(q, k, p.dim, None, 17.0, None),
                "," => p.button(q, c.dec, p.fg, None, 17.0, None),
                _ => p.button(q, k, p.fg, None, 17.0, None),
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn run(s: &str) -> String { let mut c = Core::new(false); for k in s.split(' ') { if k.chars().all(|c| c.is_ascii_digit() || c == ',') { for d in k.chars() { c.press(&d.to_string()); } } else { c.press(k); } } if c.error { "E".into() } else { c.screen() } }
    #[test]
    fn same_as_python() {
        for (a, b) in [("0,1 + 0,2 =", "0,3"), ("1 ÷ 3 × 3 =", "1"), ("200 + 10 % =", "220"), ("5 ÷ 0 =", "E"), ("999999999999999 × 999999999999999 =", "9,999999999999980e+29".replace("9,999999999999980", "1,000000").replace("29", "30").as_str()),
            ("1234567,5 + 0 =", "1 234 567,5"), ("2 − 5 =", "-3"), ("10 ÷ 4 =", "2,5"), ("123456789012345 × 123456789012345 =", "1,524158e+28"), ("1 ÷ 7 =", "0,1428571429"), ("50 %", "0,5"), ("2 + 3 × 4 =", "20")] {
            assert_eq!(run(a), b, "{a}");
        }
        assert_eq!(Dec::parse("1234567890123456789012345678").mul(Dec::parse("9876543210987654321098765432")).trim(), Dec { m: 1219326311370217952261850326, e: 28 }.trim());
    }
}
