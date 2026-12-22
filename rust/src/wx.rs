//! Погода: open-meteo с поправкой по метеостанции, MET Norway, Яндекс, OpenWeatherMap. Всё приводится к виду
//! Open-Meteo (current / hourly / daily, коды WMO). Одна на Погоду и Метеочасы: сервер спрашиваем раз в 15 минут.
use crate::config::{Store, Words};
use crate::net::{self, query};
use crate::time::*;
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Station { pub temp: f64, code: i64, text: String, humidity: Option<f64>, wind: f64, visibility: Option<f64>, name: String, minutes: i64, km: i64, lat: f64, lon: f64, elev: f64, bias: f64 }
pub struct Fixed { text: String, pub feels: Option<f64>, visibility: Option<f64>, source: String }
pub struct Wx { pub cur: Value, pub hourly: Value, pub daily: Value, pub station: Option<Station>, pub fixed: Option<Fixed>, pub name: String, note: String, at: Option<(f64, f64)> }
pub struct NowW { pub temp: f64, pub code: i64, pub text: String, pub wind: f64, pub humidity: Option<f64>, pub visibility: Option<f64>, pub day: bool, pub source: String }

pub fn describe(code: i64) -> &'static str {
    match code {
        0 => "ясно", 1 => "почти ясно", 2 => "переменная облачность", 3 => "пасмурно", 45 => "туман", 48 => "изморозь",
        51 | 53 => "морось", 55 => "сильная морось", 56 | 57 => "ледяная морось",
        61 => "небольшой дождь", 63 => "дождь", 65 => "ливень", 66 | 67 => "ледяной дождь",
        71 => "небольшой снег", 73 => "снег", 75 => "сильный снег", 77 => "снежная крупа",
        80 | 81 => "ливень", 82 => "сильный ливень", 85 => "снегопад", 86 => "сильный снегопад",
        95 => "гроза", 96 | 99 => "гроза с градом", _ => "",
    }
}
pub const SOURCES: [(&str, &str); 5] = [("auto", "Open-Meteo + метеостанция"), ("model", "Open-Meteo, только модель"), ("metno", "MET Norway (yr.no)"), ("yandex", "Яндекс Погода"), ("owm", "OpenWeatherMap")];
/// Каким сайтам нужен свой ключ и где он в настройках.
pub fn key_field(source: &str) -> Option<&'static str> { match source { "yandex" => Some("yandex_key"), "owm" => Some("owm_key"), _ => None } }
pub fn valid_key(k: &str) -> bool { !k.is_empty() && k.len() < 100 && !k.chars().any(char::is_whitespace) }
pub fn current_source(cfg: &Value) -> &'static str {
    let key = |f: &str| valid_key(cfg[f].as_str().unwrap_or(""));
    let s = cfg["source"].as_str().filter(|s| !s.is_empty()).unwrap_or(if key("yandex_key") { "yandex" } else { "auto" });
    match SOURCES.iter().find(|x| x.0 == s) { Some(x) if key_field(x.0).is_none_or(key) => x.0, _ => "auto" }
}
type Res<T> = Result<T, String>;
fn num(v: &Value, k: &str) -> Option<f64> { v[k].as_f64() }
fn first(v: &Value, k: &str) -> Option<f64> { v[k][0].as_f64() }
fn get(url: &str, q: &[(&str, &str)]) -> Res<Value> { net::json(&format!("{url}?{}", query(q)), 10) }

pub struct Place { pub city: String, pub region: String, pub lat: f64, pub lon: f64 }
pub fn find_places(q: &str, lang: &str) -> Res<Vec<Place>> {
    let v = get("https://geocoding-api.open-meteo.com/v1/search", &[("name", q), ("count", "10"), ("language", lang)])?;
    Ok(v["results"].as_array().map(|v| v.iter().filter_map(|f| Some(Place {
        city: f["name"].as_str()?.into(), lat: num(f, "latitude")?, lon: num(f, "longitude")?,
        region: ["admin1", "admin2", "country"].iter().filter_map(|k| f[*k].as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
    })).collect()).unwrap_or_default())
}
/// Место из настроек «Погоды»: точные координаты или поиск по названию.
pub fn resolve(cfg: &Value, w: &Words) -> Res<Place> {
    let city = cfg["city"].as_str().map(String::from);
    if let (Some(lat), Some(lon)) = (num(cfg, "lat"), num(cfg, "lon")) { return Ok(Place { city: city.unwrap_or_default(), region: String::new(), lat, lon }); }
    find_places(&city.unwrap_or_else(|| w.tr("Москва")), &w.lang).map_err(|e| no_link(w, &e))?.into_iter().next().ok_or_else(|| w.tr("город не найден"))
}
pub fn no_link(w: &Words, e: &str) -> String { w.trf("нет связи ({})", &[e]) }

fn metar(m: &Value, w: &Words) -> (i64, String) {
    let wx = m["wxString"].as_str().unwrap_or("").to_uppercase();
    for (k, c, t) in [("TS", 95, "гроза"), ("SN", 73, "снег"), ("SG", 73, "снег"), ("GR", 96, "град"), ("FZRA", 66, "ледяной дождь"), ("SHRA", 80, "ливень"), ("RA", 63, "дождь"), ("DZ", 53, "морось"), ("FG", 45, "туман")] {
        if wx.contains(k) { return (c, w.tr(t)); }
    }
    let haze: Vec<_> = [("BR", "дымка"), ("FU", "смог"), ("HZ", "мгла"), ("DU", "пыль")].iter().filter(|x| wx.contains(x.0)).map(|x| w.tr(x.1)).collect();
    if !haze.is_empty() { return (45, haze.join(", ")); }
    let (c, t) = match m["cover"].as_str().unwrap_or("").to_uppercase().as_str() { "BKN" => (3, "облачно"), "OVC" => (3, "пасмурно"), "SCT" => (2, "переменная облачность"), "FEW" => (1, "почти ясно"), _ => (0, "ясно") };
    (c, w.tr(t))
}
static STATION_OFF: Mutex<f64> = Mutex::new(0.0); // станции не ответили — 30 минут только модель
fn station(lat: f64, lon: f64, w: &Words) -> Option<Station> {
    if unix() < *STATION_OFF.lock().unwrap() { return None; }
    let bbox = format!("{:.2},{:.2},{:.2},{:.2}", lat - 0.8, lon - 1.1, lat + 0.8, lon + 1.1);
    let v = match net::json(&format!("https://aviationweather.gov/api/data/metar?{}", query(&[("format", "json"), ("hours", "3"), ("bbox", &bbox)])), 5) {
        Ok(v) => v,
        Err(e) => {
            *STATION_OFF.lock().unwrap() = unix() + 1800.0;
            crate::log::line(&format!("погода: метеостанции (NOAA) не ответили ({e}) — 30 мин только модель"));
            return None;
        }
    };
    let now = unix();
    let (km, m) = v.as_array()?.iter().filter_map(|m| {
        num(m, "temp")?;
        if now - num(m, "obsTime").unwrap_or(0.0) > 9000.0 { return None; }
        let km = ((num(m, "lat")? - lat) * 111.0).hypot((num(m, "lon")? - lon) * 111.0 * lat.to_radians().cos());
        (km <= 80.0).then_some((km, m))
    }).min_by(|a, b| a.0.total_cmp(&b.0).then(num(b.1, "obsTime").unwrap_or(0.0).total_cmp(&num(a.1, "obsTime").unwrap_or(0.0))))?;
    let (code, text) = metar(m, w);
    let t = num(m, "temp")?;
    let sat = |t: f64| (17.625 * t / (243.04 + t)).exp();
    let full = m["name"].as_str().or(m["icaoId"].as_str()).unwrap_or("");
    let name = full.split(',').next().unwrap_or("").replace(" Intl", "");
    Some(Station {
        temp: t, code, text, humidity: num(m, "dewp").map(|d| (100.0 * sat(d) / sat(t)).round()), wind: num(m, "wspd").unwrap_or(0.0) * 0.514, visibility: num(m, "visib").map(|v| v * 1.609),
        name: if full.contains("Intl") { w.tr("аэропорт ") + &name.replace("Almaty", &w.tr("Алматы")) } else { name },
        minutes: ((now - num(m, "obsTime")?) / 60.0) as i64, km: km.round() as i64, lat: num(m, "lat")?, lon: num(m, "lon")?, elev: num(m, "elev").unwrap_or(0.0), bias: 0.0,
    })
}
fn openmeteo(lat: f64, lon: f64, source: &str, w: &Words) -> Res<Wx> {
    const URL: &str = "https://api.open-meteo.com/v1/forecast";
    let mut v = get(URL, &[("latitude", &lat.to_string()), ("longitude", &lon.to_string()),
        ("current", "temperature_2m,weather_code,wind_speed_10m,relative_humidity_2m,is_day,apparent_temperature,pressure_msl,wind_direction_10m,wind_gusts_10m"),
        ("hourly", "temperature_2m,weather_code,precipitation_probability,is_day"), ("daily", "weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset,uv_index_max,precipitation_probability_max"),
        ("wind_speed_unit", "ms"), ("timezone", "auto"), ("forecast_days", "4")])?;
    if num(&v["current"], "temperature_2m").is_none() { return Err("пустой ответ".into()); }
    let mut st = if source == "model" { None } else { station(lat, lon, w) };
    if let Some(s) = st.as_mut().filter(|s| s.km > 5) {
        // на сколько модель ошибается на станции прямо сейчас — на столько поправим и здесь
        match get(URL, &[("latitude", &s.lat.to_string()), ("longitude", &s.lon.to_string()), ("elevation", &s.elev.to_string()), ("current", "temperature_2m")]).ok().and_then(|a| num(&a["current"], "temperature_2m")) {
            Some(t) => s.bias = s.temp - t,
            None => st = None,
        }
    }
    let at = num(&v, "latitude").zip(num(&v, "longitude"));
    Ok(Wx { cur: v["current"].take(), hourly: v["hourly"].take(), daily: v["daily"].take(), station: st, fixed: None, name: String::new(), note: String::new(), at })
}
fn site(cur: Value, hourly: Value, daily: Value, fixed: Fixed) -> Wx { Wx { cur, hourly, daily, station: None, fixed: Some(fixed), name: String::new(), note: String::new(), at: None } }

fn yandex_code(c: &str) -> (i64, &str) {
    match c {
        "clear" => (0, "ясно"), "partly-cloudy" => (2, "малооблачно"), "cloudy" => (3, "облачно с прояснениями"), "overcast" => (3, "пасмурно"), "drizzle" => (53, "морось"),
        "light-rain" => (61, "небольшой дождь"), "rain" | "moderate-rain" => (63, "дождь"), "heavy-rain" => (65, "сильный дождь"), "continuous-heavy-rain" => (65, "ливень"), "showers" => (81, "ливень"),
        "wet-snow" => (66, "дождь со снегом"), "light-snow" => (71, "небольшой снег"), "snow" => (73, "снег"), "snow-showers" => (75, "снегопад"), "hail" => (96, "град"),
        "thunderstorm" => (95, "гроза"), "thunderstorm-with-rain" => (95, "дождь с грозой"), "thunderstorm-with-hail" => (96, "гроза с градом"), c => (3, c),
    }
}
fn push(m: &mut Map<String, Value>, k: &str, v: Value) { if let Value::Array(a) = m.entry(k).or_insert_with(|| json!([])) { a.push(v); } }
fn yandex(lat: f64, lon: f64, key: &str, w: &Words) -> Res<Wx> {
    let lang = match w.lang.as_str() { "en" | "es" => "en_US", "uk" => "uk_UA", _ => "ru_RU" };
    let y = net::json_with(&format!("https://api.weather.yandex.ru/v2/forecast?{}", query(&[("lat", &lat.to_string()), ("lon", &lon.to_string()), ("lang", lang), ("limit", "4"), ("hours", "true")])),
        &[("X-Yandex-Weather-Key", key), ("X-Yandex-API-Key", key)], 10)?;
    let f = &y["fact"];
    let temp = num(f, "temp").ok_or("пустой ответ")?;
    let (code, text) = yandex_code(f["condition"].as_str().unwrap_or(""));
    let (mut d, mut h) = (Map::new(), Map::new());
    for x in y["forecasts"].as_array().map(|v| v.as_slice()).unwrap_or(&[]) {
        let (date, part) = (x["date"].as_str().unwrap_or(""), &x["parts"]["day"]);
        let night = if x["parts"]["night"].is_object() { &x["parts"]["night"] } else { part };
        push(&mut d, "time", date.into());
        push(&mut d, "weather_code", yandex_code(part["condition"].as_str().unwrap_or("")).0.into());
        push(&mut d, "temperature_2m_max", json!(num(part, "temp_max").or(num(part, "temp_avg")).unwrap_or(0.0)));
        push(&mut d, "temperature_2m_min", json!(num(night, "temp_min").or(num(part, "temp_min")).unwrap_or(0.0)));
        push(&mut d, "precipitation_probability_max", part["prec_prob"].clone());
        let (a, b) = (x["sunrise"].as_str(), x["sunset"].as_str());
        for (k, v) in [("sunrise", a), ("sunset", b)] { push(&mut d, k, v.map(|v| format!("{date}T{v}")).unwrap_or_default().into()); }
        for q in x["hours"].as_array().map(|v| v.as_slice()).unwrap_or(&[]) {
            let n: i32 = q["hour"].as_str().and_then(|s| s.parse().ok()).or(q["hour"].as_i64().map(|v| v as i32)).unwrap_or(0);
            let t = format!("{n:02}:30");
            push(&mut h, "time", format!("{date}T{n:02}:00").into());
            push(&mut h, "temperature_2m", json!(num(q, "temp").unwrap_or(0.0)));
            push(&mut h, "weather_code", yandex_code(q["condition"].as_str().unwrap_or("")).0.into());
            push(&mut h, "precipitation_probability", q["prec_prob"].clone());
            push(&mut h, "is_day", json!((a.unwrap_or("06:00") <= t.as_str() && t.as_str() <= b.unwrap_or("18:00")) as i32));
        }
    }
    let dir = ["n", "ne", "e", "se", "s", "sw", "w", "nw"].iter().position(|x| Some(*x) == f["wind_dir"].as_str()).map(|i| i as f64 * 45.0);
    let cur = json!({"temperature_2m": temp, "weather_code": code, "wind_speed_10m": num(f, "wind_speed").unwrap_or(0.0), "relative_humidity_2m": f["humidity"], "is_day": (f["daytime"].as_str().unwrap_or("d") == "d") as i32,
        "pressure_msl": num(f, "pressure_mm").map(|p| p / 0.750062).or(num(f, "pressure_pa")), "wind_direction_10m": dir, "wind_gusts_10m": f["wind_gust"]});
    Ok(site(cur, h.into(), d.into(), Fixed { text: w.tr(text), feels: num(f, "feels_like"), visibility: None, source: w.tr("Яндекс Погода") }))
}
#[derive(Default)]
struct Day { t: Vec<f64>, codes: Vec<(i32, i64)>, pop: Vec<f64>, uv: Vec<f64> }
type Days = std::collections::BTreeMap<String, Day>;
fn daily(days: Days) -> Map<String, Value> {
    let mut d = Map::new();
    let top = |v: &[f64]| v.iter().copied().reduce(f64::max);
    for (k, x) in days.into_iter().take(4) {
        push(&mut d, "time", k.into());
        // погода дня — та, что около 14 часов, а не ночная
        push(&mut d, "weather_code", x.codes.iter().min_by_key(|c| (c.0 - 14).abs()).map(|c| c.1).unwrap_or(3).into());
        push(&mut d, "temperature_2m_max", json!(top(&x.t)));
        push(&mut d, "temperature_2m_min", json!(x.t.iter().copied().reduce(f64::min)));
        push(&mut d, "precipitation_probability_max", json!(top(&x.pop)));
        push(&mut d, "uv_index_max", json!(top(&x.uv)));
    }
    d
}
fn hour_key(n: &Now) -> String { format!("{:04}-{:02}-{:02}T{:02}:00", n.year, n.month, n.day, n.h) }
fn day_key(n: &Now) -> String { format!("{:04}-{:02}-{:02}", n.year, n.month, n.day) }
fn yr_code(s: &str) -> (i64, bool) {
    let b = s.split('_').next().unwrap_or("");
    let c = if b.contains("thunder") { 95 } else { match b {
        "clearsky" => 0, "fair" => 1, "partlycloudy" => 2, "fog" => 45, "lightrain" => 61, "rain" => 63, "heavyrain" => 65, "lightrainshowers" | "rainshowers" => 80, "heavyrainshowers" => 82,
        "lightsleet" | "sleet" | "lightsleetshowers" | "sleetshowers" => 66, "heavysleet" | "heavysleetshowers" => 67, "lightsnow" => 71, "snow" => 73, "heavysnow" => 75, "lightsnowshowers" | "snowshowers" => 85, "heavysnowshowers" => 86, _ => 3 } };
    (c, !s.ends_with("_night"))
}
// MET Norway требует, чтобы программа называла себя (иначе 403); личных данных тут нет
const AGENT: (&str, &str) = ("User-Agent", "LiquidDesktopWidgets/1.0 github.com/Hirtou/liquid-desktop");
fn metno(lat: f64, lon: f64, w: &Words) -> Res<Wx> {
    let (a, b) = (format!("{lat:.4}"), format!("{lon:.4}"));
    let v = net::json_with(&format!("https://api.met.no/weatherapi/locationforecast/2.0/complete?{}", query(&[("lat", &a), ("lon", &b)])), &[AGENT], 10)?;
    let s = v["properties"]["timeseries"].as_array().ok_or("пустой ответ")?;
    let off = local_offset() as i64;
    let (mut h, mut days) = (Map::new(), Days::new());
    for x in s {
        let Some(u) = x["time"].as_str().and_then(unix_of) else { continue };
        let t = split(u as i64 + off);
        let det = &x["data"]["instant"]["details"];
        let Some(temp) = num(det, "air_temperature") else { continue };
        let hour = &x["data"]["next_1_hours"];
        let nxt = if hour.is_object() { hour } else { &x["data"]["next_6_hours"] };
        let sym = nxt["summary"]["symbol_code"].as_str().unwrap_or("");
        let (code, day) = if sym.is_empty() { (3, true) } else { yr_code(sym) };
        let pop = num(&nxt["details"], "probability_of_precipitation");
        if hour.is_object() {
            for (k, v) in [("time", hour_key(&t).into()), ("temperature_2m", json!(temp)), ("weather_code", code.into()), ("precipitation_probability", json!(pop)), ("is_day", json!(day as i32))] { push(&mut h, k, v); }
        }
        let d = days.entry(day_key(&t)).or_default();
        d.t.push(temp);
        if !sym.is_empty() { d.codes.push((t.h, code)); }
        d.pop.extend(pop);
        d.uv.extend(num(det, "ultraviolet_index_clear_sky"));
    }
    let d0 = &s.first().ok_or("пустой ответ")?["data"];
    let det = &d0["instant"]["details"];
    let (code, day) = yr_code(d0["next_1_hours"]["summary"]["symbol_code"].as_str().unwrap_or("cloudy"));
    let mut d = daily(days);
    let o = format!("{}{:02}:{:02}", if off < 0 { '-' } else { '+' }, off.abs() / 3600, off.abs() / 60 % 60);
    if let Ok(v) = net::json_with(&format!("https://api.met.no/weatherapi/sunrise/3.0/sun?{}", query(&[("lat", &a), ("lon", &b), ("date", &iso(today())), ("offset", &o)])), &[AGENT], 10) {
        for k in ["sunrise", "sunset"] { if let Some(t) = v["properties"][k]["time"].as_str().and_then(|s| s.get(..16)) { d.insert(k.into(), json!([t])); } }
    }
    let cur = json!({"temperature_2m": num(det, "air_temperature").ok_or("пустой ответ")?, "weather_code": code, "wind_speed_10m": num(det, "wind_speed").unwrap_or(0.0), "relative_humidity_2m": num(det, "relative_humidity").map(f64::round),
        "is_day": day as i32, "pressure_msl": det["air_pressure_at_sea_level"], "wind_direction_10m": det["wind_from_direction"], "wind_gusts_10m": det["wind_speed_of_gust"]});
    Ok(site(cur, h.into(), d.into(), Fixed { text: w.tr(describe(code)), feels: None, visibility: None, source: "MET Norway (yr.no)".into() }))
}
fn owm_code(i: i64) -> i64 {
    match i { 200..=299 => 95, 300..=399 => 53, 500 => 61, 501 => 63, 502..=504 => 65, 511 | 611..=616 => 66, 520..=599 => 80, 600 => 71, 601 => 73, 602 => 75, 620..=699 => 85, 700..=799 => 45, 800 => 0, 801 => 1, 802 => 2, _ => 3 }
}
fn owm(lat: f64, lon: f64, key: &str, w: &Words) -> Res<Wx> {
    let lang = match w.lang.as_str() { "en" => "en", "uk" => "ua", "es" => "es", _ => "ru" };
    let ask = |n: &str| net::json_with(&format!("https://api.openweathermap.org/data/2.5/{n}?{}", query(&[("lat", &lat.to_string()), ("lon", &lon.to_string()), ("appid", key), ("units", "metric"), ("lang", lang)])), &[], 10);
    let (cur, fc) = (ask("weather")?, ask("forecast")?);
    let tz = cur["timezone"].as_i64().unwrap_or(0); // время места, а не компьютера
    let local = |v: &Value| split(v.as_i64().unwrap_or(0) + tz);
    let (mut h, mut days) = (Map::new(), Days::new());
    let list = fc["list"].as_array().cloned().unwrap_or_default();
    for (i, x) in list.iter().enumerate() {
        let ts = x["dt"].as_i64().unwrap_or(0) + tz;
        let code = owm_code(x["weather"][0]["id"].as_i64().unwrap_or(803));
        let pop = (num(x, "pop").unwrap_or(0.0) * 100.0).round();
        let m = &x["main"];
        let t0 = num(m, "temp").unwrap_or(0.0);
        let t1 = list.get(i + 1).and_then(|n| num(&n["main"], "temp")).unwrap_or(t0);
        for k in 0..3 { // прогноз по 3 часа — по часам, температура плавно к следующей точке
            for (n, v) in [("time", hour_key(&split(ts + k * 3600)).into()), ("temperature_2m", json!(t0 + (t1 - t0) * k as f64 / 3.0)), ("weather_code", code.into()), ("precipitation_probability", json!(pop)), ("is_day", json!((x["sys"]["pod"].as_str().unwrap_or("d") == "d") as i32))] { push(&mut h, n, v); }
        }
        let t = split(ts);
        let d = days.entry(day_key(&t)).or_default();
        d.t.extend([num(m, "temp_max"), num(m, "temp_min")].into_iter().flatten());
        d.codes.push((t.h, code));
        d.pop.push(pop);
    }
    let m = &cur["main"];
    let temp = num(m, "temp").ok_or("пустой ответ")?;
    days.entry(day_key(&local(&cur["dt"]))).or_default().t.push(temp);
    let mut d = daily(days);
    for k in ["sunrise", "sunset"] { if cur["sys"][k].is_i64() { let n = local(&cur["sys"][k]); d.insert(k.into(), json!([format!("{}T{:02}:{:02}", day_key(&n), n.h, n.m)])); } }
    let w0 = &cur["weather"][0];
    let c = json!({"temperature_2m": temp, "weather_code": owm_code(w0["id"].as_i64().unwrap_or(803)), "wind_speed_10m": num(&cur["wind"], "speed").unwrap_or(0.0), "relative_humidity_2m": m["humidity"], "is_day": w0["icon"].as_str().unwrap_or("d").ends_with('d') as i32,
        "pressure_msl": num(m, "sea_level").or(num(m, "pressure")), "wind_direction_10m": cur["wind"]["deg"], "wind_gusts_10m": cur["wind"]["gust"]});
    Ok(site(c, h.into(), d.into(), Fixed { text: w0["description"].as_str().unwrap_or("").into(), feels: num(m, "feels_like"), visibility: num(&cur, "visibility").map(|v| v / 1000.0), source: "OpenWeatherMap".into() }))
}
fn fetch(cfg: &Value, w: &Words) -> Res<Wx> {
    let p = resolve(cfg, w)?;
    let source = current_source(cfg);
    // выбранный сайт; не ответил — Open-Meteo; не ответил и он — yr.no без ключа. Под погодой пишем, кто не ответил
    let mut chain = vec![];
    if key_field(source).is_some() || source == "metno" { chain.push(source); }
    chain.push("openmeteo");
    if source != "metno" { chain.push("metno"); }
    let (mut note, mut last) = (String::new(), String::new());
    for s in chain {
        let key = key_field(s).and_then(|f| cfg[f].as_str()).unwrap_or("");
        let r = match s { "yandex" => yandex(p.lat, p.lon, key, w), "owm" => owm(p.lat, p.lon, key, w), "metno" => metno(p.lat, p.lon, w), _ => openmeteo(p.lat, p.lon, source, w) };
        match r {
            Ok(mut d) => {
                if let Some(f) = &mut d.fixed { f.source = format!("{note}{}", f.source); }
                d.name = p.city;
                d.note = note;
                return Ok(d);
            }
            Err(e) => {
                crate::log::line(&format!("погода: источник {s} не ответил ({e})"));
                let label = if s == "openmeteo" { if source == "auto" || source == "model" { w.tr(SOURCES.iter().find(|x| x.0 == source).unwrap().1) } else { "Open-Meteo".into() } } else { w.tr(SOURCES.iter().find(|x| x.0 == s).unwrap().1) };
                note += &if e == "401" || e == "403" { w.trf("{} не принял ключ — ", &[&label]) } else { w.trf("{} не ответил ({}) — ", &[&label, &e]) };
                last = e;
            }
        }
    }
    Err(no_link(w, &last))
}
impl Wx {
    /// На сколько поправлена модель (для часов и «ощущается»).
    pub fn bias(&self) -> f64 { self.station.as_ref().map(|s| s.bias).unwrap_or(0.0) }
    pub fn feels(&self) -> Option<f64> { self.fixed.as_ref().and_then(|f| f.feels).or(num(&self.cur, "apparent_temperature").map(|v| v + self.bias())) }
    /// Погода «сейчас»: станция в самом месте — как есть, дальше — модель с её поправкой, нет станции — модель.
    pub fn now(&self, w: &Words) -> NowW {
        let c = &self.cur;
        let code = c["weather_code"].as_f64().unwrap_or(3.0) as i64;
        let m = NowW { temp: num(c, "temperature_2m").unwrap_or(0.0), code, text: w.tr(describe(code)), wind: num(c, "wind_speed_10m").unwrap_or(0.0), humidity: num(c, "relative_humidity_2m"), visibility: None,
            day: num(c, "is_day").unwrap_or(1.0) != 0.0, source: self.note.clone() + &w.tr("модель Open-Meteo") };
        if let Some(f) = &self.fixed { return NowW { text: if f.text.is_empty() { m.text } else { f.text.clone() }, visibility: f.visibility, source: f.source.clone(), ..m }; }
        let Some(s) = &self.station else { return m };
        if s.km <= 5 { return NowW { temp: s.temp, code: s.code, text: s.text.clone(), wind: s.wind, humidity: s.humidity, visibility: s.visibility, source: w.trf("метеостанция {}, {} мин назад", &[&s.name, &s.minutes.to_string()]), ..m }; }
        NowW { temp: m.temp + s.bias, code: s.code, text: s.text.clone(), visibility: s.visibility,
            source: self.note.clone() + &w.trf("модель, поправка {:+.0f}° по станции {} ({} км, {} мин назад)", &[&format!("{:+.0}", s.bias), &s.name, &s.km.to_string(), &s.minutes.to_string()]), ..m }
    }
    pub fn sun(&self) -> Option<(&str, &str)> { Some((self.daily["sunrise"][0].as_str()?.get(11..16)?, self.daily["sunset"][0].as_str()?.get(11..16)?)) }
    /// Номер текущего часа в почасовом прогнозе.
    pub fn hour(&self) -> Option<usize> { let k = hour_key(&now()); self.hourly["time"].as_array()?.iter().position(|t| t.as_str().is_some_and(|t| t >= k.as_str())) }
}
/// Осадки по коду WMO; туман — сухо.
fn wet(c: i64) -> Option<&'static str> { match c { ..=50 => None, 95..=99 => Some("storm"), 71..=77 | 85 | 86 => Some("snow"), _ => Some("rain") } }
/// Градусы и ветер — только целыми числами: остров на Python форматирует их как целые и от «-7.0» падает.
/// Для острова: резкая смена на ближайшие 3 часа (weather_alert.json) и сводка (weather_now.json).
fn save_files(d: &Wx, w: &Words, root: &std::path::Path) {
    let (cur, h, t) = (d.now(w), &d.hourly, now());
    let times = h["time"].as_array().cloned().unwrap_or_default();
    let wet_now = wet(cur.code);
    let key = hour_key(&t);
    let alert = times.iter().position(|x| x == key.as_str()).and_then(|i| (i + 1..(i + 4).min(times.len())).find_map(|j| {
        let kind = wet(h["weather_code"][j].as_f64()? as i64);
        let sure = h["precipitation_probability"][j].as_f64().is_none_or(|p| p >= 50.0);
        let (event, kind) = match (wet_now, kind) { (None, Some(k)) if sure => ("start", k), (Some(k), None) => ("stop", k), _ => return None };
        let at = times[j].as_str()?;
        let min = (stamp(at)? - stamp(&key)?) / 60 - t.m as i64;
        Some(json!({"key": format!("{event}-{kind}-{at}"), "event": event, "kind": kind, "at": at.get(11..16)?, "minutes": min.max(0), "temp": cur.temp.round() as i64, "updated": unix()}))
    })).unwrap_or_else(|| json!({}));
    let hours: Vec<Value> = d.hour().map(|s| (s + 1..(s + 6).min(times.len())).map(|i| json!({"t": times[i].as_str().and_then(|s| s.get(11..16)), "code": h["weather_code"][i], "day": h["is_day"][i].as_i64().unwrap_or(1),
        "temp": h["temperature_2m"][i].as_f64().map(|v| (v + d.bias()).round() as i64), "pop": h["precipitation_probability"][i]})).collect()).unwrap_or_default();
    let day = |k: &str| first(&d.daily, k).map(|v| v.round() as i64);
    let snap = json!({"updated": unix(), "city": d.name, "lat": d.at.map(|a| a.0), "lon": d.at.map(|a| a.1), "temp": cur.temp.round() as i64, "code": cur.code, "is_day": cur.day as i32, "text": cur.text, "feels": d.feels().map(|v| v.round() as i64),
        "hi": day("temperature_2m_max"), "lo": day("temperature_2m_min"), "rain": first(&d.daily, "precipitation_probability_max"), "wind": cur.wind.round() as i64, "hours": hours});
    for (n, v) in [("weather_alert.json", alert), ("weather_now.json", snap)] {
        let (p, tmp) = (root.join(n), root.join(format!("{n}.tmp")));
        if std::fs::write(&tmp, v.to_string()).is_ok() { let _ = std::fs::rename(&tmp, &p); }
    }
}

// ---------- одна погода на всех ----------
#[derive(Clone)]
pub struct Shared { pub data: Option<Arc<Wx>>, pub error: String, pub version: u32, pub epoch: u32, at: Option<Instant>, asked: u32, busy: bool }
static S: Mutex<Shared> = Mutex::new(Shared { data: None, error: String::new(), version: 0, epoch: 0, at: None, asked: 0, busy: false });
pub fn shared() -> Shared { S.lock().unwrap().clone() }
/// Место или сайт сменили: погода, солнце и воздух — заново.
pub fn refresh_all() { S.lock().unwrap().epoch += 1; crate::bg::wake(); }
/// Не пора ли спросить погоду (зовут виджеты каждый такт).
pub fn need(st: &Store) {
    let mut s = S.lock().unwrap();
    let wait = Duration::from_secs(if s.error.is_empty() { 900 } else { 60 });
    if s.busy || (s.asked == s.epoch && s.at.is_some_and(|t| t.elapsed() < wait)) { return; }
    s.busy = true;
    s.asked = s.epoch;
    drop(s);
    let (cfg, w, root) = (st.section("weather"), st.words.clone(), (!st.read_only).then(|| st.root.clone()));
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(|| fetch(&cfg, &w)).unwrap_or_else(|_| Err(w.trf("нет связи ({})", &["?"])));
        if let (Ok(d), Some(root)) = (&r, root) { let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| save_files(d, &w, &root))); }
        let mut s = S.lock().unwrap();
        s.busy = false;
        s.at = Some(Instant::now());
        s.version += 1;
        match r { Ok(d) => { s.data = Some(Arc::new(d)); s.error.clear(); } Err(e) => s.error = e }
        drop(s);
        crate::bg::wake();
    });
}
