//! What to drink and when: daily goal, schedule share and pace. Pure logic, no UI.

use crate::i18n::{self, Units, tr, trf};
use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sex {
    Female,
    Male,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub sex: Option<Sex>,
    pub age: Option<u32>,
    pub weight_kg: Option<f32>,
    /// Manual daily goal override in ml; `None` computes it from EFSA / weight.
    pub goal_ml: Option<u32>,
}

/// Water per kg of body weight by age band: a dietetics rule of thumb, widely used but without a
/// study behind these exact numbers (see `sources`).
pub fn ml_per_kg(age: Option<u32>) -> f32 {
    match age {
        Some(..=30) => 40.0,
        Some(31..=55) | None => 35.0,
        Some(56..=75) => 30.0,
        Some(_) => 25.0,
    }
}

/// Women carry less body water per kg on average (about 50-55 % against 60 %).
pub fn sex_factor(sex: Option<Sex>) -> f32 {
    match sex {
        Some(Sex::Female) => 0.9,
        Some(Sex::Male) => 1.0,
        None => 0.95,
    }
}

/// EFSA adequate intake of total water (drinks and food): 2.0 L for women, 2.5 L for men.
fn reference_ml(sex: Option<Sex>) -> f32 {
    match sex {
        Some(Sex::Female) => 2000.0,
        Some(Sex::Male) => 2500.0,
        None => 2250.0,
    }
}

/// About a fifth of the water we need comes with food (EFSA); the rest is drunk.
const FROM_DRINKS: f32 = 0.8;

/// Recommended water to drink in a whole day, in ml.
pub fn daily_goal_ml(p: &Profile) -> u32 {
    if let Some(goal) = p.goal_ml {
        return goal.clamp(500, 6000);
    }
    let total = match p.weight_kg {
        Some(kg) => kg * ml_per_kg(p.age) * sex_factor(p.sex),
        // EFSA keeps the same intake for all adults, so age only counts together with weight.
        None => reference_ml(p.sex),
    };
    round50((total * FROM_DRINKS).clamp(1200.0, 4500.0))
}

/// One sentence telling where the daily goal comes from.
pub fn explain(p: &Profile, units: Units) -> String {
    if p.goal_ml.is_some() {
        return tr("Objetivo diario fijado manualmente.").to_owned();
    }
    let sex = match p.sex {
        Some(Sex::Female) => tr(", ajustado ×0,9 por ser mujer"),
        Some(Sex::Male) => "",
        None => tr(", ajustado ×0,95 al no indicar sexo"),
    };
    let age = match p.age {
        Some(..=30) => tr(" (hasta 30 años)"),
        Some(31..=55) => tr(" (de 31 a 55 años)"),
        Some(56..=75) => tr(" (de 56 a 75 años)"),
        Some(_) => tr(" (más de 75 años)"),
        None => "",
    };
    match p.weight_kg {
        Some(kg) => {
            let drink = kg * ml_per_kg(p.age) * sex_factor(p.sex) * FROM_DRINKS;
            let limit = if drink < 1200.0 {
                trf(" Lo subo a {min}, el mínimo que uso.", &[("min", &units.total(1200))])
            } else if drink > 4500.0 {
                trf(" Lo dejo en {max}, el máximo que uso.", &[("max", &units.total(4500))])
            } else {
                String::new()
            };
            let weight = match units {
                Units::Metric => format!("{kg:.0} kg"),
                Units::Imperial => format!("{:.0} lb", i18n::kg_to_lb(kg)),
            };
            let rate = match units {
                Units::Metric => format!("{:.0} ml/kg", ml_per_kg(p.age)),
                Units::Imperial => {
                    let oz_per_lb = format!("{:.2}", ml_per_kg(p.age) / i18n::ML_PER_FL_OZ / i18n::LB_PER_KG).replace('.', i18n::current().decimal());
                    format!("{oz_per_lb} fl oz/lb")
                }
            };
            trf(
                "{weight} × {rate}{age}{sex}, menos el 20 % que ya te da la comida.{limit} Las cuentas por peso son orientativas.",
                &[("weight", &weight), ("rate", &rate), ("age", &age), ("sex", &sex), ("limit", &limit)],
            )
        }
        None => {
            let base = match p.sex {
                Some(Sex::Female) => trf("{amount} de agua al día a las mujeres", &[("amount", &units.total(2000))]),
                Some(Sex::Male) => trf("{amount} de agua al día a los hombres", &[("amount", &units.total(2500))]),
                None => trf("entre {low} y {high} de agua al día", &[("low", &units.total(2000)), ("high", &units.total(2500))]),
            };
            let hint = if p.age.is_some() { tr("Indica tu peso para que cuente también tu edad.") } else { tr("Indica tu peso y tu edad para afinarlo.") };
            trf("La EFSA recomienda {base}, y la comida aporta un 20 %. {hint}", &[("base", &base), ("hint", &hint)])
        }
    }
}

/// Forgets the drinks that count towards the current window (what the total shows); older ones stay.
pub fn forget_window(drinks: &mut Vec<Drink>, schedule: &Schedule, now: NaiveDateTime) {
    if let Some(since) = schedule.last_start(now) {
        drinks.retain(|d| d.at < since);
    }
}

/// The studies behind `daily_goal_ml` for this profile: (short name, link, what it says).
pub fn sources(p: &Profile) -> Vec<(&'static str, &'static str, &'static str)> {
    if p.goal_ml.is_some() {
        return Vec::new();
    }
    let efsa = (
        "EFSA (2010)",
        "https://doi.org/10.2903/j.efsa.2010.1459",
        tr("Valores de referencia para el agua: 2 L al día para mujeres y 2,5 L para hombres, contando la comida."),
    );
    let iom = ("IOM (2005)", "https://doi.org/10.17226/10925", tr("Alrededor del 80 % del agua llega con lo que bebemos y el 20 % con la comida."));
    let vivanti = (
        "Vivanti (2012)",
        "https://pubmed.ncbi.nlm.nih.gov/23093341/",
        tr("Revisión de las fórmulas por kilo de peso: son estimaciones prácticas de origen poco claro."),
    );
    match p.weight_kg {
        Some(_) => vec![efsa, iom, vivanti],
        None => vec![efsa, iom],
    }
}

pub fn round50(ml: f32) -> u32 {
    ((ml / 50.0).round() * 50.0) as u32
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    /// Minutes after midnight.
    pub start: u32,
    /// Minutes after midnight; at or before `start` means the window ends the next day.
    pub end: u32,
    /// Monday first.
    pub days: [bool; 7],
    /// The daily goal is spread over the hours you are awake.
    pub awake_hours: f32,
}

impl Default for Schedule {
    fn default() -> Self {
        Self { start: 9 * 60, end: 17 * 60, days: [true, true, true, true, true, false, false], awake_hours: 16.0 }
    }
}

impl Schedule {
    pub fn minutes(&self) -> u32 {
        match (self.end % 1440 + 1440 - self.start % 1440) % 1440 {
            0 => 1440,
            m => m,
        }
    }

    /// Fraction of the daily goal that belongs to the window.
    pub fn share(&self) -> f32 {
        (self.minutes() as f32 / 60.0 / self.awake_hours.max(1.0)).clamp(0.0, 1.0)
    }

    fn start_time(&self) -> Option<NaiveTime> {
        NaiveTime::from_num_seconds_from_midnight_opt(self.start % 1440 * 60, 0)
    }

    fn active(&self, day: &NaiveDate) -> bool {
        self.days[day.weekday().num_days_from_monday() as usize]
    }

    /// Start of the latest window that opened at or before `now`.
    pub fn last_start(&self, now: NaiveDateTime) -> Option<NaiveDateTime> {
        let start = self.start_time()?;
        (0..=7).map(|back| now.date() - TimeDelta::days(back)).filter(|d| self.active(d)).map(|d| d.and_time(start)).find(|s| *s <= now)
    }

    pub fn next_start(&self, now: NaiveDateTime) -> Option<NaiveDateTime> {
        let start = self.start_time()?;
        (0..=7).map(|ahead| now.date() + TimeDelta::days(ahead)).filter(|d| self.active(d)).map(|d| d.and_time(start)).find(|s| *s > now)
    }

    /// The window `now` falls in, as (start, end).
    pub fn window_at(&self, now: NaiveDateTime) -> Option<(NaiveDateTime, NaiveDateTime)> {
        let start = self.last_start(now)?;
        let end = start + TimeDelta::minutes(self.minutes() as i64);
        (now < end).then_some((start, end))
    }
}

/// The part of the daily goal to drink inside the schedule window.
pub fn period_goal(daily: u32, schedule: &Schedule) -> u32 {
    round50(daily as f32 * schedule.share()).max(50)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drink {
    pub at: NaiveDateTime,
    pub ml: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    /// Outside the schedule.
    Asleep,
    /// Goal reached.
    Done,
    /// On pace or ahead.
    Happy,
    /// A bit behind, less than a glass.
    Fine,
    /// A glass behind: time to drink.
    Thirsty,
    /// Two glasses behind.
    Parched,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Status {
    pub mood: Mood,
    /// Drunk since the current (or last) window opened.
    pub drunk: u32,
    pub goal: u32,
    /// How many ml behind an even pace through the window.
    pub behind: u32,
}

fn drunk_since(drinks: &[Drink], since: Option<NaiveDateTime>) -> u32 {
    drinks.iter().filter(|d| since.is_some_and(|s| d.at >= s)).fold(0u32, |acc, d| acc.saturating_add(d.ml))
}

pub fn status(now: NaiveDateTime, drinks: &[Drink], schedule: &Schedule, daily: u32, glass: u32) -> Status {
    let goal = period_goal(daily, schedule);
    let drunk = drunk_since(drinks, schedule.last_start(now));
    let done = |mood| Status { mood, drunk, goal, behind: 0 };
    let Some((start, end)) = schedule.window_at(now) else { return done(Mood::Asleep) };
    if drunk >= goal {
        return done(Mood::Done);
    }
    let due = goal as f32 * (now - start).num_seconds() as f32 / (end - start).num_seconds() as f32;
    let behind = (due - drunk as f32).max(0.0) as u32;
    let mood = if behind >= 2 * glass {
        Mood::Parched
    } else if behind >= glass {
        Mood::Thirsty
    } else if drunk as f32 >= due {
        Mood::Happy
    } else {
        Mood::Fine
    };
    Status { mood, drunk, goal, behind }
}

/// When the buddy should come back after hiding: once an even pace through the window has
/// caught up with what you drank plus one more glass. Never sooner than 15 minutes, never in the
/// last minutes of the window; once the goal is met, or outside the schedule, it waits for the
/// next window. `None` when no day of the week is active.
pub fn comeback(now: NaiveDateTime, drinks: &[Drink], schedule: &Schedule, daily: u32, glass: u32) -> Option<NaiveDateTime> {
    let next_window = || schedule.next_start(now);
    let Some((start, end)) = schedule.window_at(now) else { return next_window() };
    let goal = period_goal(daily, schedule);
    let drunk = drunk_since(drinks, Some(start));
    if drunk >= goal {
        return next_window();
    }
    let share = drunk.saturating_add(glass) as f64 / goal as f64;
    let due = start + TimeDelta::seconds(((end - start).num_seconds() as f64 * share) as i64);
    let latest = end - TimeDelta::minutes(10);
    let at = due.min(latest).max(now + TimeDelta::minutes(15));
    // The glass that completes the goal is due at the very end: ask for it at `latest`.
    if at > latest { next_window() } else { Some(at) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DaySummary {
    pub date: NaiveDate,
    pub drunk: u32,
    pub goal: u32,
    pub active: bool,
}

/// Water drunk during the schedule window starting on `date` (or on calendar `date` if that day is off).
fn drunk_for_day(date: NaiveDate, drinks: &[Drink], schedule: &Schedule) -> u32 {
    let active = schedule.active(&date);
    if active && let Some(start_time) = schedule.start_time() {
        let start = date.and_time(start_time);
        let end = start + TimeDelta::minutes(schedule.minutes() as i64);
        drinks.iter().filter(|d| d.at >= start && d.at < end).fold(0u32, |acc, d| acc.saturating_add(d.ml))
    } else {
        drinks.iter().filter(|d| d.at.date() == date).fold(0u32, |acc, d| acc.saturating_add(d.ml))
    }
}

/// Daily summaries for the last `days` days ending on today's schedule day (oldest first).
pub fn history(now: NaiveDateTime, drinks: &[Drink], schedule: &Schedule, daily: u32, days: usize) -> Vec<DaySummary> {
    let today = schedule.window_at(now).map_or(now.date(), |(s, _)| s.date());
    let goal = period_goal(daily, schedule);
    (0..days)
        .rev()
        .map(|back| {
            let date = today - TimeDelta::days(back as i64);
            DaySummary { date, drunk: drunk_for_day(date, drinks, schedule), goal, active: schedule.active(&date) }
        })
        .collect()
}

/// Consecutive scheduled days meeting the goal (skipping days off; an unfinished today does not break the streak).
pub fn streak(now: NaiveDateTime, drinks: &[Drink], schedule: &Schedule, daily: u32) -> u32 {
    let today = schedule.window_at(now).map_or(now.date(), |(s, _)| s.date());
    let goal = period_goal(daily, schedule);
    let mut count = 0;
    for back in 0..90 {
        let date = today - TimeDelta::days(back);
        if !schedule.active(&date) {
            continue;
        }
        if drunk_for_day(date, drinks, schedule) >= goal {
            count += 1;
        } else if back == 0 {
            continue;
        } else {
            break;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-14 is a Monday.
    fn at(day: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    fn profile(sex: Option<Sex>, age: Option<u32>, weight_kg: Option<f32>) -> Profile {
        Profile { sex, age, weight_kg, goal_ml: None }
    }

    #[test]
    fn goal_without_profile_is_what_efsa_says_to_drink() {
        assert_eq!(daily_goal_ml(&Profile::default()), 1800);
        assert_eq!(daily_goal_ml(&profile(Some(Sex::Female), None, None)), 1600);
        assert_eq!(daily_goal_ml(&profile(Some(Sex::Male), Some(80), None)), 2000, "age needs the weight");
    }

    #[test]
    fn goal_uses_weight_age_and_sex() {
        assert_eq!(daily_goal_ml(&profile(Some(Sex::Male), Some(25), Some(80.0))), 2550);
        assert_eq!(daily_goal_ml(&profile(Some(Sex::Female), Some(40), Some(60.0))), 1500);
        assert_eq!(daily_goal_ml(&profile(None, None, Some(70.0))), 1850);
    }

    #[test]
    fn goal_is_clamped_to_a_safe_range() {
        assert_eq!(daily_goal_ml(&profile(Some(Sex::Male), Some(20), Some(150.0))), 4500);
        assert_eq!(daily_goal_ml(&profile(Some(Sex::Female), Some(80), Some(40.0))), 1200);
    }

    #[test]
    fn work_hours_get_their_share_of_the_day() {
        let work = Schedule::default();
        assert_eq!(work.minutes(), 480);
        assert_eq!(work.share(), 0.5);
        assert_eq!(period_goal(2400, &work), 1200);
        let all_day = Schedule { start: 7 * 60, end: 23 * 60, ..Schedule::default() };
        assert_eq!(period_goal(2400, &all_day), 2400);
        let night = Schedule { start: 22 * 60, end: 6 * 60, ..Schedule::default() };
        assert_eq!(night.minutes(), 480);
        let nonstop = Schedule { start: 0, end: 0, ..Schedule::default() };
        assert_eq!(nonstop.minutes(), 1440);
        let corrupt = Schedule { start: 5000, end: 7, ..Schedule::default() };
        assert!(corrupt.minutes() <= 1440, "a hand-edited file must not underflow");
    }

    #[test]
    fn window_respects_hours_and_days() {
        let s = Schedule::default();
        assert_eq!(s.window_at(at(14, 10, 0)), Some((at(14, 9, 0), at(14, 17, 0))));
        assert_eq!(s.window_at(at(14, 8, 59)), None);
        assert_eq!(s.window_at(at(14, 17, 0)), None);
        assert_eq!(s.window_at(at(19, 10, 0)), None, "saturday is off");
        assert_eq!(s.next_start(at(18, 18, 0)), Some(at(21, 9, 0)), "friday evening waits for monday");
    }

    #[test]
    fn night_shift_belongs_to_the_day_it_starts() {
        let s = Schedule { start: 22 * 60, end: 6 * 60, days: [false, false, false, false, true, false, false], ..Schedule::default() };
        assert_eq!(s.window_at(at(19, 3, 0)), Some((at(18, 22, 0), at(19, 6, 0))));
        assert_eq!(s.window_at(at(19, 7, 0)), None);
    }

    #[test]
    fn mood_follows_the_pace() {
        let s = Schedule::default();
        let mood = |now, drinks: &[Drink]| status(now, drinks, &s, 2000, 250).mood;
        let sip = |h| Drink { at: at(14, h, 30), ml: 250 };
        assert_eq!(status(at(14, 9, 0), &[], &s, 2000, 250).goal, 1000);
        assert_eq!(mood(at(14, 9, 0), &[]), Mood::Happy);
        assert_eq!(mood(at(14, 10, 0), &[]), Mood::Fine);
        assert_eq!(mood(at(14, 11, 0), &[]), Mood::Thirsty);
        assert_eq!(mood(at(14, 13, 0), &[]), Mood::Parched);
        assert_eq!(mood(at(14, 13, 0), &[sip(9), sip(11)]), Mood::Happy);
        assert_eq!(mood(at(14, 13, 0), &[sip(9), sip(10), sip(11), sip(12)]), Mood::Done);
        assert_eq!(mood(at(19, 13, 0), &[]), Mood::Asleep);
    }

    #[test]
    fn comes_back_when_the_next_glass_is_due() {
        // 9:00-17:00, 1000 ml in the window: one 250 ml glass every two hours
        let s = Schedule::default();
        let back = |now, drinks: &[Drink]| comeback(now, drinks, &s, 2000, 250);
        let sip = |h, m| Drink { at: at(14, h, m), ml: 250 };
        assert_eq!(back(at(14, 10, 0), &[sip(10, 0)]), Some(at(14, 13, 0)), "on pace: the next glass at 13:00");
        assert_eq!(back(at(14, 15, 0), &[sip(15, 0)]), Some(at(14, 15, 15)), "behind: soon, but not at once");
        assert_eq!(back(at(14, 16, 40), &[sip(16, 40)]), Some(at(15, 9, 0)), "too late today: tomorrow morning");
        let done = [sip(9, 30), sip(10, 30), sip(11, 30), sip(12, 30)];
        assert_eq!(back(at(14, 12, 30), &done), Some(at(15, 9, 0)), "goal met: next window");
        assert_eq!(back(at(14, 11, 30), &done[..3]), Some(at(14, 16, 50)), "the last glass: before the window closes");
        assert_eq!(back(at(19, 12, 0), &[]), Some(at(21, 9, 0)), "saturday: monday morning");
        let never = Schedule { days: [false; 7], ..Schedule::default() };
        assert_eq!(comeback(at(14, 10, 0), &[], &never, 2000, 250), None);
    }

    #[test]
    fn the_explanation_mentions_the_limits() {
        i18n::set(i18n::Lang::Es);
        let big = profile(Some(Sex::Male), Some(25), Some(150.0));
        assert_eq!(daily_goal_ml(&big), 4500);
        assert!(explain(&big, Units::Metric).contains("4,5 L"), "{}", explain(&big, Units::Metric));
        assert!(explain(&big, Units::Imperial).contains("152 fl oz"), "{}", explain(&big, Units::Imperial));
        let small = profile(Some(Sex::Female), Some(80), Some(30.0));
        assert_eq!(daily_goal_ml(&small), 1200);
        assert!(explain(&small, Units::Metric).contains("1,2 L"), "{}", explain(&small, Units::Metric));
        assert!(explain(&small, Units::Imperial).contains("41 fl oz"), "{}", explain(&small, Units::Imperial));
    }

    #[test]
    fn a_reset_forgets_only_the_current_window() {
        let s = Schedule::default();
        let mut drinks = vec![Drink { at: at(14, 10, 0), ml: 500 }, Drink { at: at(15, 9, 30), ml: 250 }, Drink { at: at(15, 11, 0), ml: 250 }];
        forget_window(&mut drinks, &s, at(15, 12, 0));
        assert_eq!(drinks, vec![Drink { at: at(14, 10, 0), ml: 500 }], "yesterday stays in the history");
        assert_eq!(status(at(15, 12, 0), &drinks, &s, 2000, 250).drunk, 0);
    }

    #[test]
    fn each_window_starts_from_zero() {
        let s = Schedule::default();
        let monday = [Drink { at: at(14, 10, 0), ml: 500 }];
        assert_eq!(status(at(14, 20, 0), &monday, &s, 2000, 250).drunk, 500, "evening still shows the day");
        assert_eq!(status(at(15, 10, 0), &monday, &s, 2000, 250).drunk, 0);
    }

    #[test]
    fn custom_daily_goal_overrides_and_clamps() {
        let p = Profile { goal_ml: Some(3200), ..Profile::default() };
        assert_eq!(daily_goal_ml(&p), 3200);
        assert!(sources(&p).is_empty());
        assert_eq!(daily_goal_ml(&Profile { goal_ml: Some(100), ..Profile::default() }), 500);
        assert_eq!(daily_goal_ml(&Profile { goal_ml: Some(9000), ..Profile::default() }), 6000);
    }

    #[test]
    fn history_groups_last_seven_days() {
        let s = Schedule::default();
        let drinks = [Drink { at: at(14, 10, 0), ml: 1000 }, Drink { at: at(16, 12, 0), ml: 500 }];
        let days = history(at(16, 13, 0), &drinks, &s, 2000, 7);
        assert_eq!(days.len(), 7);
        assert_eq!(days[4].drunk, 1000);
        assert_eq!(days[6].drunk, 500);
        assert_eq!(days[6].goal, 1000);
        assert!(days[6].active);
    }

    #[test]
    fn streak_counts_active_days_and_skips_days_off_and_unfinished_today() {
        let s = Schedule::default();
        // 2026-12-21 is Monday; 19-20 (Sat-Sun) are off; 18 (Fri) and 17 (Thu) met 1000 ml.
        let drinks = [Drink { at: at(17, 10, 0), ml: 1000 }, Drink { at: at(18, 10, 0), ml: 1000 }, Drink { at: at(21, 10, 0), ml: 250 }];
        assert_eq!(streak(at(21, 11, 0), &drinks, &s, 2000), 2);
        let with_today = [Drink { at: at(17, 10, 0), ml: 1000 }, Drink { at: at(18, 10, 0), ml: 1000 }, Drink { at: at(21, 10, 0), ml: 1000 }];
        assert_eq!(streak(at(21, 11, 0), &with_today, &s, 2000), 3);
    }
}
