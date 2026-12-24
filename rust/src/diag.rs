//! Почему виджета не видно: раз в две секунды проверяем каждый и пишем в журнал, когда ответ меняется.
//! Личного нет: у обычных окон не пишем ни заголовков, ни имён программ — только что окно есть.
use crate::{app::{App, Win}, log, win::{self, Top}};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;

/// Что известно о рисовании одного виджета.
pub struct Seen { pub since: Instant, pub frames: u32, pub error: String, pub draw: String, look: Option<Instant>, share: Option<f32>, bad: u8, healed: u8 }
impl Default for Seen { fn default() -> Seen { Seen { since: Instant::now(), frames: 0, error: String::new(), draw: String::new(), look: None, share: None, bad: 0, healed: 0 } } }
#[derive(Default)]
pub struct Diag { at: Option<Instant>, was: HashMap<String, String>, desk: String, glass: String, desks: u32 }

fn size(r: &RECT) -> String { format!("{}x{} @{},{}", r.right - r.left, r.bottom - r.top, r.left, r.top) }
fn inside(c: &RECT, q: &RECT) -> bool { q.left <= c.left && q.top <= c.top && q.right >= c.right && q.bottom >= c.bottom }

/// Доля непрозрачных точек рисунка (BGRA, умноженный на прозрачность), которые есть и на экране. None — сверять нечего.
fn share(want: &[u8], got: &[u8], w: usize, skip: impl Fn(i32, i32) -> bool) -> Option<f32> {
    if want.len() != got.len() { return None; }
    let (mut n, mut ok) = (0u32, 0u32);
    for (i, (a, b)) in want.chunks_exact(4).zip(got.chunks_exact(4)).enumerate() {
        if a[3] < 250 || skip((i % w) as i32, (i / w) as i32) { continue; }
        n += 1;
        ok += (0..3).all(|k| a[k].abs_diff(b[k]) <= 60) as u32;
    }
    (n >= 40).then(|| ok as f32 / n as f32)
}

/// (коротко — по нему видно, что ответ сменился; подробно; виноват ли обычный ход дел)
fn judge(w: &Win, top: &[Top], mons: &[RECT], game: bool, glass: bool) -> (String, String, bool) {
    let r = |a: &str, b: String| (a.to_string(), b, false);
    let Some(h) = w.hwnd else { return r("НЕ ВИДЕН: окна нет", String::new()) };
    let (seen, cloak) = win::state(h);
    let c = w.card();
    if !win::exists(h) { return r("НЕ ВИДЕН: Windows закрыла его окно", String::new()); }
    if !seen { return r("НЕ ВИДЕН: окно скрыто", String::new()); }
    if cloak != 0 { return r("НЕ ВИДЕН: окно спрятала система", format!("код {cloak}, другой рабочий стол?")); }
    if !mons.iter().any(|m| c.left < m.right && c.right > m.left && c.top < m.bottom && c.bottom > m.top) { return r("НЕ ВИДЕН: стоит за краем экрана", size(&c)); }
    let q = win::rect(h);
    if q.right - q.left < 20 || q.bottom - q.top < 20 { return r("НЕ ВИДЕН: окно нулевого размера", size(&q)); }
    if (q.left, q.top) != w.pos { return r("НЕ ВИДЕН: окно не там, где должно быть", format!("сейчас {}, а нужно {},{}", size(&q), w.pos.0, w.pos.1)); }
    let me = top.iter().position(|t| t.h == h).unwrap_or(0);
    if let Some(d) = top[..me].iter().find(|t| t.shell && inside(&c, &t.r)) { return r("НЕ ВИДЕН: оказался ПОД рабочим столом", d.name()); }
    if let Some(t) = top[..me].iter().find(|t| t.solid && inside(&c, &t.r)) { return (format!("закрыт окном {}", t.name()), size(&t.r), t.plain); }
    if game { return (match top.iter().find(|t| t.front) { Some(t) => format!("на паузе: считаю, что идёт игра на весь экран ({})", t.name()), None => "на паузе: игра на весь экран".into() }, String::new(), true); }
    if !w.log.error.is_empty() { return r("НЕ ВИДЕН: не показывается кадр", w.log.error.clone()); }
    if !w.log.draw.is_empty() { return r("рисуется с ошибкой", w.log.draw.clone()); }
    if !glass { return r("НЕ ВИДЕН: нет картинки рабочего стола, рисовать не на чем", String::new()); }
    if w.log.frames == 0 { return r("НЕ ВИДЕН: ни одного кадра не показано", String::new()); }
    if w.log.bad >= 3 { return r("НЕ ВИДЕН: окно на месте и нарисовано, но на экране его нет", format!("совпало {:.0}%", w.log.share.unwrap_or(0.0) * 100.0)); }
    if w.log.share.is_some() && w.log.bad == 0 { return r("виден", format!("на экране совпало {:.0}%", w.log.share.unwrap_or(0.0) * 100.0)); }
    r("на месте", "с экраном ещё не сверен".into())
}

/// Сверить рисунок виджета с тем, что на самом деле на экране.
fn compare(app: &mut App, i: usize, top: &[Top]) {
    let w = &app.wins[i];
    let Some(h) = w.hwnd else { return };
    let q = win::rect(h);
    let me = top.iter().position(|t| t.h == h).unwrap_or(0);
    let over: Vec<RECT> = top[..me].iter().filter(|t| !t.through).map(|t| t.r).collect();
    let (cw, ch) = (w.s.content.w as i32, w.s.content.h as i32);
    let s = match (app.g.read(&w.s.content), win::grab(RECT { left: q.left, top: q.top, right: q.left + cw, bottom: q.top + ch })) {
        (Ok(a), Some(b)) => share(&a, &b.px, cw as usize, |x, y| { let (x, y) = (x + q.left, y + q.top); over.iter().any(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom) }),
        _ => None,
    };
    let l = &mut app.wins[i].log;
    l.look = Some(Instant::now());
    if let Some(s) = s {
        l.share = Some(s);
        l.bad = if s < 0.2 { l.bad.saturating_add(1) } else { 0 };
        if l.bad > 0 && l.bad < 3 { l.look = None; } // мог поменяться прямо во время сверки — посмотреть ещё
    }
}

pub fn tick(app: &mut App) {
    if app.diag.at.is_some_and(|t| t.elapsed().as_millis() < 2000) || app.menu_open { return; }
    app.diag.at = Some(Instant::now());
    let mut d = std::mem::take(&mut app.diag);
    let mons = app.mon_rects();
    let top = win::stack();
    // стол снизу вверх: что лежит под виджетами и над ними; обычные программы не перечисляем
    let desk = top.iter().rev().filter(|t| !t.class.starts_with("LiquidDesktop")).filter(|t| t.shell || (!t.plain && mons.iter().any(|m| inside(m, &t.r)))).map(|t| format!("  {} {}{}{}{}", t.name(), size(&t.r), if t.icons { ", ярлыки" } else { "" }, if t.solid || t.shell { "" } else { ", прозрачное" }, if t.topmost { ", поверх всех" } else { "" })).collect::<Vec<_>>().join("\n");
    if desk != d.desk && d.desks < 60 { d.desks += 1; log::line(&format!("рабочий стол и окна на весь экран, снизу вверх:\n{desk}")); d.desk = desk; }
    let glass = app.g.about_desk();
    if glass != d.glass { log::line(&format!("фон под виджетами: {glass}")); d.glass = glass; }
    let has = app.g.has_desk();
    // сверка с экраном: по одному за раз, новый — сразу, дальше раз в пять минут
    if has && !app.game && !win::FULL.load(std::sync::atomic::Ordering::Relaxed) && app.dragged().is_none() {
        let next = (0..app.wins.len()).filter(|i| { let w = &app.wins[*i]; w.hwnd.is_some() && !w.covered && w.log.since.elapsed().as_secs() >= 3 && w.log.look.is_none_or(|t| t.elapsed() > Duration::from_secs(300)) }).max_by_key(|i| app.wins[*i].log.look.map_or(Duration::MAX, |t| t.elapsed()));
        if let Some(i) = next { compare(app, i, &top); }
    }
    for w in &app.wins {
        if w.log.since.elapsed().as_secs() < 3 { continue; }
        let (short, more, usual) = judge(w, &top, &mons, app.game, has);
        let was = d.was.get(w.w.key());
        if was == Some(&short) || (usual && was.is_some()) || (short == "на месте" && was.is_some_and(|s| s == "виден")) { continue; }
        log::line(&format!("виджет {} «{}»: {short}{}", w.w.key(), w.w.title(), if more.is_empty() { String::new() } else { format!(" ({more})") }));
        d.was.insert(w.w.key().into(), short);
    }
    // не видно — чиним сами, не больше двух раз на виджет
    for i in 0..app.wins.len() {
        let w = &app.wins[i];
        let hidden = w.hwnd.is_some_and(|h| win::exists(h) && !win::state(h).0);
        if w.log.since.elapsed().as_secs() < 3 || w.log.healed >= 2 || !(hidden || w.log.bad >= 3) { continue; }
        log::line(&format!("виджет {}: собираю заново", w.w.key()));
        app.heal(i);
        let l = &mut app.wins[i].log;
        (l.healed, l.bad, l.look, l.share, l.since) = (l.healed + 1, 0, None, None, Instant::now());
    }
    d.was.retain(|k, _| app.wins.iter().any(|w| w.w.key() == k));
    app.diag = d;
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Проверка раз в две секунды не должна ничего стоить.
    #[test]
    fn cheap() {
        let t = Instant::now();
        let n = (0..20).map(|_| win::stack().len()).last().unwrap();
        let ms = t.elapsed().as_secs_f64() * 50.0;
        eprintln!("окон {n}, один проход {ms:.2} мс");
        assert!(ms < 60.0);
    }
    #[test]
    fn compares() {
        let want = [10u8, 200, 30, 255].repeat(100);
        assert_eq!(share(&want, &want, 10, |_, _| false), Some(1.0));
        assert_eq!(share(&want, &[200u8, 10, 30, 255].repeat(100), 10, |_, _| false), Some(0.0));
        assert_eq!(share(&want, &want, 10, |_, _| true), None);
        assert_eq!(share(&[0u8, 0, 0, 0].repeat(100), &want, 10, |_, _| false), None);
    }
}
