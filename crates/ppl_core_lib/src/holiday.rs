//! Time authority for the time-locked Advent Calendar (Dec 1 – Jan 10),
//! automatic 2026 -> 2027 New Year rollover, and New Year fireworks window.

use crate::win32_util::{local_now, LocalDateTime};
use std::sync::Mutex;
use std::time::Instant;

struct SimState {
    simulated: bool,
    base_local_secs: i64,
    anchor: Option<Instant>,
}

static SIM_STATE: Mutex<SimState> = Mutex::new(SimState {
    simulated: false,
    base_local_secs: 0,
    anchor: None,
});

pub fn is_simulated() -> bool {
    SIM_STATE.lock().map(|s| s.simulated).unwrap_or(false)
}

pub fn set_simulated_date(dt: LocalDateTime) {
    if let Ok(mut s) = SIM_STATE.lock() {
        s.simulated = true;
        s.base_local_secs = dt.to_pseudo_unix_seconds();
        s.anchor = Some(Instant::now());
    }
}

pub fn clear_simulation() {
    if let Ok(mut s) = SIM_STATE.lock() {
        s.simulated = false;
        s.base_local_secs = 0;
        s.anchor = None;
    }
}

pub fn try_parse_and_set_simulated_date(raw: &str) -> bool {
    let s = raw.trim();
    if s.is_empty() {
        return false;
    }
    // Supports "yyyy-MM-dd", "yyyy-MM-ddTHH:mm", "yyyy-MM-dd HH:mm", "yyyy-MM-ddTHH:mm:ss", "yyyy-MM-dd HH:mm:ss"
    let (date_part, time_part) = match s.find(|c| c == 'T' || c == ' ') {
        Some(idx) => (&s[..idx], Some(s[idx + 1..].trim())),
        None => (s, None),
    };
    let dparts: Vec<&str> = date_part.split('-').collect();
    if dparts.len() != 3 {
        return false;
    }
    let year = match dparts[0].parse::<i32>() {
        Ok(v) if (1970..=2200).contains(&v) => v,
        _ => return false,
    };
    let month = match dparts[1].parse::<u32>() {
        Ok(v) if (1..=12).contains(&v) => v,
        _ => return false,
    };
    let day = match dparts[2].parse::<u32>() {
        Ok(v) if (1..=31).contains(&v) => v,
        _ => return false,
    };

    let (mut hour, mut minute, mut second) = (0u32, 0u32, 0u32);
    if let Some(tp) = time_part {
        let tparts: Vec<&str> = tp.split(':').collect();
        if tparts.len() >= 2 {
            hour = tparts[0].parse::<u32>().unwrap_or(0).min(23);
            minute = tparts[1].parse::<u32>().unwrap_or(0).min(59);
            if tparts.len() >= 3 {
                second = tparts[2].parse::<u32>().unwrap_or(0).min(59);
            }
        }
    }

    set_simulated_date(LocalDateTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
    });
    true
}

pub fn now() -> LocalDateTime {
    if let Ok(s) = SIM_STATE.lock() {
        if s.simulated {
            let elapsed = s.anchor.map(|a| a.elapsed().as_secs() as i64).unwrap_or(0);
            return LocalDateTime::from_pseudo_unix_seconds(s.base_local_secs + elapsed);
        }
    }
    local_now()
}

pub fn get_season_start_year(dt: LocalDateTime) -> i32 {
    if dt.month >= 11 {
        dt.year
    } else if dt.month <= 2 {
        dt.year - 1
    } else {
        dt.year
    }
}

pub fn get_advent_day_date(day: i32, dt: LocalDateTime) -> LocalDateTime {
    let sy = get_season_start_year(dt);
    if day <= 1 {
        LocalDateTime { year: sy, month: 12, day: 1, hour: 0, minute: 0, second: 0 }
    } else if day <= 31 {
        LocalDateTime { year: sy, month: 12, day: day as u32, hour: 0, minute: 0, second: 0 }
    } else {
        let jan = (day - 31).min(31) as u32;
        LocalDateTime { year: sy + 1, month: 1, day: jan, hour: 0, minute: 0, second: 0 }
    }
}

pub fn is_advent_unlocked_at(day: i32, dt: LocalDateTime) -> bool {
    if day < 1 {
        return false;
    }
    let unlock = get_advent_day_date(day, dt);
    dt.ymd_tuple() >= unlock.ymd_tuple()
}

pub fn is_advent_unlocked(day: i32) -> bool {
    is_advent_unlocked_at(day, now())
}

pub fn is_advent_today_at(day: i32, dt: LocalDateTime) -> bool {
    if day < 1 {
        return false;
    }
    let unlock = get_advent_day_date(day, dt);
    dt.ymd_tuple() == unlock.ymd_tuple()
}

pub fn is_advent_today(day: i32) -> bool {
    is_advent_today_at(day, now())
}

pub fn get_current_advent_day(max_day: i32) -> i32 {
    let n = now();
    let mut latest = 1;
    for d in 1..=max_day {
        if is_advent_unlocked_at(d, n) {
            latest = d;
        }
    }
    latest
}

pub fn seconds_until_advent_day_at(day: i32, dt: LocalDateTime) -> i64 {
    let target = get_advent_day_date(day, dt).to_pseudo_unix_seconds();
    (target - dt.to_pseudo_unix_seconds()).max(0)
}

pub fn seconds_until_advent_day(day: i32) -> i64 {
    seconds_until_advent_day_at(day, now())
}

pub fn get_next_locked_advent_day(max_day: i32) -> i32 {
    let n = now();
    for d in 1..=max_day {
        if !is_advent_unlocked_at(d, n) {
            return d;
        }
    }
    -1
}

pub fn display_year() -> i32 {
    now().year
}

pub fn next_year_target() -> i32 {
    now().year + 1
}

pub fn is_new_year_celebration() -> bool {
    let n = now();
    n.year >= 2027 && n.month == 1 && (1..=10).contains(&n.day)
}

pub fn seconds_until_new_year() -> i64 {
    let n = now();
    let target = LocalDateTime {
        year: n.year + 1,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
    }
    .to_pseudo_unix_seconds();
    (target - n.to_pseudo_unix_seconds()).max(0)
}

pub fn format_countdown(total_secs: i64, is_ru: bool) -> String {
    if total_secs <= 0 {
        return "00:00:00".to_string();
    }
    let days = total_secs / 86400;
    let rem = total_secs % 86400;
    let h = rem / 3600;
    let m = (rem % 3600) / 60;
    let s = rem % 60;
    if days > 0 {
        format!("{}{}{:02}:{:02}:{:02}", days, if is_ru { " д " } else { "d " }, h, m, s)
    } else {
        format!("{:02}:{:02}:{:02}", h, m, s)
    }
}
