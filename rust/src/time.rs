//! Время: местное, любой город мира, дни недели и календарь.
use crate::config::Store;
use crate::widgets::{item, Menu};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Now { pub year: i32, pub month: i32, pub day: i32, pub wday: i32, pub h: i32, pub m: i32, pub s: i32 } // wday: 0 — понедельник
pub fn now() -> Now {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Now { year: t.wYear as i32, month: t.wMonth as i32, day: t.wDay as i32, wday: (t.wDayOfWeek as i32 + 6) % 7, h: t.wHour as i32, m: t.wMinute as i32, s: if cfg!(feature = "film") { second() } else { t.wSecond as i32 } }
}
#[cfg(feature = "film")]
fn second() -> i32 { (crate::film::clock() as i32 + 8) % 60 }
#[cfg(not(feature = "film"))]
fn second() -> i32 { 0 }
pub fn unix() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) }

/// Дней от 1970-01-01 и обратно.
pub fn days(y: i32, m: i32, d: i32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = y.div_euclid(400);
    let (yoe, mp) = (y - era * 400, (m as i64 + 9) % 12);
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5 + d as i64 - 1 - 719468
}
pub fn date_of(n: i64) -> (i32, i32, i32) {
    let z = n + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32, m as i32, (doy - (153 * mp + 2) / 5 + 1) as i32)
}
pub fn wday(n: i64) -> usize { (n + 3).rem_euclid(7) as usize }
pub fn today() -> i64 { let n = now(); days(n.year, n.month, n.day) }
pub fn iso(n: i64) -> String { let (y, m, d) = date_of(n); format!("{y:04}-{m:02}-{d:02}") }
pub fn from_iso(s: &str) -> Option<i64> {
    let v: Vec<i32> = s.get(..10)?.split('-').filter_map(|x| x.parse().ok()).collect();
    match v[..] { [y, m, d] if (1..=12).contains(&m) && (1..=31).contains(&d) => Some(days(y, m, d)), _ => None }
}
/// «2026-12-22T06:35» -> секунды (без пояса).
pub fn stamp(s: &str) -> Option<i64> {
    let d = from_iso(s)?;
    let t: Vec<i64> = s.get(11..16)?.split(':').filter_map(|x| x.parse().ok()).collect();
    Some(d * 86400 + t.first()? * 3600 + t.get(1)? * 60)
}
/// Время ISO с поясом («…Z», «+00:00») -> unix.
pub fn unix_of(s: &str) -> Option<f64> {
    let base = stamp(s)? as f64 + s.get(17..19).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
    let tail = s.get(16..)?;
    let Some(i) = tail.rfind(['+', '-']) else { return Some(base) };
    let (sign, t) = (if tail.as_bytes()[i] == b'-' { -1.0 } else { 1.0 }, tail[i + 1..].replace(':', ""));
    Some(base - sign * (t.get(..2)?.parse::<f64>().ok()? * 3600.0 + t.get(2..4)?.parse::<f64>().ok()? * 60.0))
}
pub fn split(t: i64) -> Now {
    let (d, s) = (t.div_euclid(86400), t.rem_euclid(86400) as i32);
    let (year, month, day) = date_of(d);
    Now { year, month, day, wday: wday(d) as i32, h: s / 3600, m: s / 60 % 60, s: s % 60 }
}
/// Сдвиг местного времени от UTC, секунд.
pub fn local_offset() -> i32 {
    let n = now();
    let t = days(n.year, n.month, n.day) * 86400 + (n.h * 3600 + n.m * 60 + n.s) as i64 - unix() as i64;
    (t as f64 / 900.0).round() as i32 * 900
}

pub const ZONES: [(&str, &str); 40] = [
    ("Алматы", "Asia/Almaty"), ("Астана", "Asia/Almaty"), ("Ташкент", "Asia/Tashkent"), ("Бишкек", "Asia/Bishkek"),
    ("Душанбе", "Asia/Dushanbe"), ("Москва", "Europe/Moscow"), ("Калининград", "Europe/Kaliningrad"), ("Самара", "Europe/Samara"),
    ("Екатеринбург", "Asia/Yekaterinburg"), ("Омск", "Asia/Omsk"), ("Новосибирск", "Asia/Novosibirsk"), ("Красноярск", "Asia/Krasnoyarsk"),
    ("Иркутск", "Asia/Irkutsk"), ("Владивосток", "Asia/Vladivostok"), ("Минск", "Europe/Minsk"), ("Киев", "Europe/Kiev"),
    ("Тбилиси", "Asia/Tbilisi"), ("Ереван", "Asia/Yerevan"), ("Баку", "Asia/Baku"), ("Стамбул", "Europe/Istanbul"),
    ("Берлин", "Europe/Berlin"), ("Варшава", "Europe/Warsaw"), ("Париж", "Europe/Paris"), ("Рим", "Europe/Rome"),
    ("Мадрид", "Europe/Madrid"), ("Лондон", "Europe/London"), ("Дубай", "Asia/Dubai"), ("Дели", "Asia/Calcutta"),
    ("Бангкок", "Asia/Bangkok"), ("Сингапур", "Asia/Singapore"), ("Пекин", "Asia/Shanghai"), ("Сеул", "Asia/Seoul"),
    ("Токио", "Asia/Tokyo"), ("Сидней", "Australia/Sydney"), ("Нью-Йорк", "America/New_York"), ("Торонто", "America/Toronto"),
    ("Чикаго", "America/Chicago"), ("Мехико", "America/Mexico_City"), ("Лос-Анджелес", "America/Los_Angeles"), ("Сан-Паулу", "America/Sao_Paulo"),
];
pub fn cities() -> impl Iterator<Item = &'static (&'static str, &'static str)> { ZONES.iter() }

thread_local! { static OFF: RefCell<HashMap<String, (i64, Option<i32>)>> = RefCell::default(); }
/// Сдвиг пояса от UTC сейчас: город из списка, «Europe/Moscow», «UTC+5». None — такого пояса нет.
pub fn offset_of(name: &str) -> Option<i32> {
    let slot = unix() as i64 / 600; // летнее время переключается по часам — раз в 10 минут достаточно
    if let Some((s, o)) = OFF.with_borrow(|m| m.get(name).copied()) { if s == slot { return o; } }
    let o = ask_offset(name);
    OFF.with_borrow_mut(|m| m.insert(name.into(), (slot, o)));
    o
}
fn ask_offset(name: &str) -> Option<i32> {
    let zone = cities().find(|c| c.0 == name).map(|c| c.1).unwrap_or(name);
    if zone.get(..3).is_some_and(|x| x.eq_ignore_ascii_case("utc") || x.eq_ignore_ascii_case("gmt")) {
        let rest = zone[3..].trim();
        if rest.is_empty() { return Some(0); }
        let t = rest.trim_start_matches(['+', '-']);
        let (h, m) = t.split_once(':').unwrap_or((t, "0"));
        let v = h.parse::<i32>().ok()? * 3600 + m.parse::<i32>().ok()? * 60;
        return (v < 86400).then_some(if rest.starts_with('-') { -v } else { v });
    }
    let h = |s: &str| windows::core::HSTRING::from(s);
    let c = windows::Globalization::Calendar::new().ok()?;
    c.ChangeCalendarSystem(&h("GregorianCalendar")).ok()?;
    // имена, которых Windows не знает, и страны, где справочник Windows отстал (Казахстан — UTC+5 с 2024, Мексика без летнего времени)
    let zone = match zone { "Europe/Kyiv" => "Europe/Kiev", "Asia/Kolkata" => "Asia/Calcutta", "Asia/Almaty" => "Asia/Tashkent", "America/Mexico_City" => "America/Costa_Rica", z => z };
    c.ChangeTimeZone(&h(zone)).ok()?;
    c.ChangeClock(&h("24HourClock")).ok()?;
    c.SetToNow().ok()?;
    let t = days(c.Year().ok()?, c.Month().ok()?, c.Day().ok()?) * 86400 + (c.Hour().ok()? * 3600 + c.Minute().ok()? * 60 + c.Second().ok()?) as i64;
    Some(((t - unix() as i64) as f64 / 900.0).round() as i32 * 900)
}

/// Время для часов: по их поясу; «Авто» — как в Windows. Второе — секунды с долями.
pub fn zoned(st: &Store, key: &str) -> (Now, f64) {
    let name = st.str(key, "tz", "auto");
    let off = if name == "auto" || name.is_empty() { None } else { offset_of(&name) };
    let u = unix();
    let n = split(u as i64 + off.unwrap_or_else(local_offset) as i64);
    (n, n.s as f64 + u.fract())
}
pub fn tz_menu(st: &Store, key: &str) -> Menu {
    let cur = st.str(key, "tz", "auto");
    let auto = cur.is_empty() || cur == "auto";
    let o = local_offset();
    let mut v = vec![item(st.trf("Авто — как в Windows ({})", &[&format!("UTC{}{:02}", if o < 0 { '-' } else { '+' }, o.abs() / 3600)]), auto, 700), Menu::Line];
    v.extend(cities().enumerate().map(|(i, c)| item(st.tr(c.0), cur == c.0, 701 + i as u32)));
    v.extend([Menu::Line, item(st.tr("Другой пояс…"), false, 799)]);
    Menu::Sub(st.trf("Часовой пояс: {}", &[&if auto { st.tr("Авто") } else { st.tr(&cur) }]), v)
}
/// Пункт меню про пояс. true — это было про него.
pub fn tz_command(st: &mut Store, key: &str, id: u32) -> bool {
    let name = match id {
        700 => "auto",
        701..=798 => match cities().nth(id as usize - 701) { Some(c) => c.0, None => return false },
        799 => {
            let cur = st.str(key, "tz", "auto");
            crate::ask::text(key, 799, &st.tr("Часовой пояс"), &st.tr("Пояс как Europe/Moscow или смещение как UTC+5:"), if cur == "auto" { "" } else { &cur }, false);
            return true;
        }
        _ => return false,
    };
    st.set(key, "tz", name.into());
    st.save();
    true
}
pub fn tz_answer(st: &mut Store, key: &str, text: &str) {
    let t = text.trim();
    if t.is_empty() { return; }
    if offset_of(t).is_none() { crate::ask::info(&st.tr("Часовой пояс"), &st.tr("Такого пояса нет. Пример: Europe/Moscow или UTC+5.")); return; }
    st.set(key, "tz", t.into());
    st.save();
}
pub const DAYS: [&str; 7] = ["пн", "вт", "ср", "чт", "пт", "сб", "вс"];

#[cfg(test)]
mod tests {
    /// Зимние сдвиги, посчитанные zoneinfo в Python 22.12.2026.
    #[test]
    fn zones_like_python() {
        let want = [("Алматы", 18000), ("Астана", 18000), ("Ташкент", 18000), ("Бишкек", 21600), ("Душанбе", 18000), ("Москва", 10800), ("Калининград", 7200), ("Самара", 14400), ("Екатеринбург", 18000), ("Омск", 21600), ("Новосибирск", 25200), ("Красноярск", 25200), ("Иркутск", 28800), ("Владивосток", 36000), ("Минск", 10800), ("Киев", 7200), ("Тбилиси", 14400), ("Ереван", 14400), ("Баку", 14400), ("Стамбул", 10800), ("Берлин", 3600), ("Варшава", 3600), ("Париж", 3600), ("Рим", 3600), ("Мадрид", 3600), ("Лондон", 0), ("Дубай", 14400), ("Дели", 19800), ("Бангкок", 25200), ("Сингапур", 28800), ("Пекин", 28800), ("Сеул", 32400), ("Токио", 32400), ("Сидней", 39600), ("Нью-Йорк", -18000), ("Торонто", -18000), ("Чикаго", -21600), ("Мехико", -21600), ("Лос-Анджелес", -28800), ("Сан-Паулу", -10800)];
        let bad: Vec<_> = want.iter().filter(|(c, o)| super::offset_of(c) != Some(*o)).map(|(c, o)| (c, o, super::offset_of(c))).collect();
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(super::offset_of("UTC-3:30"), Some(-12600));
        assert_eq!(super::unix_of("2026-12-22T10:00:00Z"), Some(1797933600.0));
        assert_eq!(super::iso(super::days(2024, 2, 29) + 1), "2024-03-01");
    }
}
