//! Translate-ready formatting: weekday and month names and the usual date order
//! for a few languages. Pure text, no dependencies. This is the small piece the
//! standalone real-time translator can call; full language translation lives there.

use crate::local::LocalTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    En,
    Es,
    Fr,
    De,
    Pt,
    It,
    Ja,
    Zh,
}

const EN_DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const EN_MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];
const ES_DAYS: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
const ES_MONTHS: [&str; 12] = [
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre",
];
const FR_DAYS: [&str; 7] = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];
const FR_MONTHS: [&str; 12] = [
    "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre",
];
const DE_DAYS: [&str; 7] = ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"];
const DE_MONTHS: [&str; 12] = [
    "Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember",
];
const PT_DAYS: [&str; 7] =
    ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"];
const PT_MONTHS: [&str; 12] = [
    "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro",
];
const IT_DAYS: [&str; 7] = ["domenica", "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato"];
const IT_MONTHS: [&str; 12] = [
    "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre",
];
const JA_DAYS: [&str; 7] = ["日曜日", "月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日"];
const ZH_DAYS: [&str; 7] = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];

impl Locale {
    /// `en`, `en-US`, `es`, `fr`, `de`, `pt`, `pt-BR`, `it`, `ja`, `zh`, `zh-CN` (case-insensitive).
    pub fn parse(tag: &str) -> Option<Self> {
        let lang = tag.trim().split(['-', '_']).next()?.to_ascii_lowercase();
        Some(match lang.as_str() {
            "en" => Locale::En,
            "es" => Locale::Es,
            "fr" => Locale::Fr,
            "de" => Locale::De,
            "pt" => Locale::Pt,
            "it" => Locale::It,
            "ja" => Locale::Ja,
            "zh" => Locale::Zh,
            _ => return None,
        })
    }

    pub fn tag(self) -> &'static str {
        match self {
            Locale::En => "en",
            Locale::Es => "es",
            Locale::Fr => "fr",
            Locale::De => "de",
            Locale::Pt => "pt",
            Locale::It => "it",
            Locale::Ja => "ja",
            Locale::Zh => "zh",
        }
    }

    /// `weekday`: 0 = Sunday ... 6 = Saturday.
    pub fn weekday_name(self, weekday: u32) -> &'static str {
        let i = (weekday % 7) as usize;
        match self {
            Locale::En => EN_DAYS[i],
            Locale::Es => ES_DAYS[i],
            Locale::Fr => FR_DAYS[i],
            Locale::De => DE_DAYS[i],
            Locale::Pt => PT_DAYS[i],
            Locale::It => IT_DAYS[i],
            Locale::Ja => JA_DAYS[i],
            Locale::Zh => ZH_DAYS[i],
        }
    }

    /// `month`: 1 ... 12. Japanese and Chinese use numbers, so this returns "".
    pub fn month_name(self, month: u32) -> &'static str {
        let i = (month.clamp(1, 12) - 1) as usize;
        match self {
            Locale::En => EN_MONTHS[i],
            Locale::Es => ES_MONTHS[i],
            Locale::Fr => FR_MONTHS[i],
            Locale::De => DE_MONTHS[i],
            Locale::Pt => PT_MONTHS[i],
            Locale::It => IT_MONTHS[i],
            Locale::Ja | Locale::Zh => "",
        }
    }

    /// Long date and time as a person in that language would read it.
    pub fn format(self, t: &LocalTime) -> String {
        let d = &t.datetime;
        let day = self.weekday_name(t.weekday());
        let mon = self.month_name(d.month);
        let hms24 = format!("{:02}:{:02}:{:02}", d.hour, d.minute, d.second);
        match self {
            Locale::En => {
                let h12 = if d.hour.is_multiple_of(12) { 12 } else { d.hour % 12 };
                let ampm = if d.hour < 12 { "AM" } else { "PM" };
                format!("{day}, {mon} {}, {}, {h12}:{:02}:{:02} {ampm}", d.day, d.year, d.minute, d.second)
            }
            Locale::Es | Locale::Pt => format!("{day}, {} de {mon} de {}, {hms24}", d.day, d.year),
            Locale::Fr | Locale::It => format!("{day} {} {mon} {}, {hms24}", d.day, d.year),
            Locale::De => format!("{day}, {}. {mon} {}, {hms24}", d.day, d.year),
            Locale::Ja => format!("{}年{}月{}日 {day} {hms24}", d.year, d.month, d.day),
            Locale::Zh => format!("{}年{}月{}日 {day} {hms24}", d.year, d.month, d.day),
        }
    }
}
