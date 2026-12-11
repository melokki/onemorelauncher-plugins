//! Host-owned settings. Only an explicitly selected calendar identifier or legacy name is persisted.
use crate::MANIFEST;
use oml_plugin_sdk::{
    manifest::Manifest,
    settings::{Value, Values, resolve},
};
use std::sync::OnceLock;

pub(crate) const DEFAULT_DAYS: u8 = 7;
pub(crate) const MAX_DAYS: u8 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Preferences {
    pub days: u8,
    pub show_past: bool,
    pub show_all_day: bool,
    pub default_calendar: String,
    pub sunday_first: bool,
    pub week_numbers: bool,
    pub event_indicators: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            days: DEFAULT_DAYS,
            show_past: true,
            show_all_day: true,
            default_calendar: String::new(),
            sunday_first: false,
            week_numbers: false,
            event_indicators: true,
        }
    }
}

impl Preferences {
    pub fn from_settings(overrides: &Values) -> Result<Self, String> {
        static MANIFEST_SCHEMA: OnceLock<Manifest> = OnceLock::new();
        let manifest = MANIFEST_SCHEMA.get_or_init(|| {
            Manifest::from_reader(MANIFEST.as_bytes()).expect("valid embedded Agenda manifest")
        });
        let values = resolve(&manifest.settings, overrides)?;
        let (Some(Value::Integer(days)), Some(Value::Boolean(show_past)),
            Some(Value::Boolean(show_all_day)), Some(Value::Text(default_calendar))) = (
                values.get("schedule-days"), values.get("show-past"),
                values.get("show-all-day"), values.get("default-calendar"),
            ) else {
            return Err("Invalid Agenda settings schema".into());
        };
        let days = u8::try_from(*days).map_err(|_| "Invalid schedule duration".to_owned())?;
        if !(1..=MAX_DAYS).contains(&days) {
            return Err("Invalid schedule duration".into());
        }
        let (Some(Value::Text(week_start)), Some(Value::Boolean(week_numbers)), Some(Value::Boolean(event_indicators))) = (
            values.get("calendar-week-start"), values.get("calendar-week-numbers"), values.get("calendar-event-indicators"),
        ) else { return Err("Invalid calendar settings schema".into()); };
        Ok(Self {
            days,
            show_past: *show_past,
            show_all_day: *show_all_day,
            default_calendar: default_calendar.trim().to_owned(),
            sunday_first: week_start == "Sunday",
            week_numbers: *week_numbers,
            event_indicators: *event_indicators,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_defaults_match_preferences() {
        assert_eq!(Preferences::from_settings(&Values::new()).unwrap(), Preferences::default());
    }

    #[test]
    fn calendar_preferences_are_independent_and_default_compatible() {
        let values = Values::from([
            ("calendar-week-start".into(), Value::Text("Sunday".into())),
            ("calendar-week-numbers".into(), Value::Boolean(true)),
            ("calendar-event-indicators".into(), Value::Boolean(false)),
        ]);
        let actual = Preferences::from_settings(&values).unwrap();
        assert_eq!(actual, Preferences { sunday_first: true, week_numbers: true,
            event_indicators: false, ..Preferences::default() });
        assert!(Preferences::from_settings(&Values::from([
            ("calendar-week-start".into(), Value::Text("Friday".into())),
        ])).is_err());
    }

    #[test]
    fn invalid_or_unknown_settings_are_rejected() {
        for (id, value) in [
            ("schedule-days", Value::Integer(0)),
            ("schedule-days", Value::Integer(31)),
            ("show-past", Value::Text("false".into())),
            ("unknown", Value::Boolean(true)),
        ] {
            let values = Values::from([(id.into(), value)]);
            assert!(Preferences::from_settings(&values).is_err());
        }
    }
}
