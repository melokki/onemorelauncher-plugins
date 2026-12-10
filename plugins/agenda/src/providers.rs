//! OS adapters belong to the plugin, never the launcher.
use crate::{CalendarError, Snapshot};

pub trait CalendarProvider {
    fn load(&mut self) -> Result<Snapshot, CalendarError>;
}

#[derive(Default)]
pub struct NativeProvider;

impl CalendarProvider for NativeProvider {
    fn load(&mut self) -> Result<Snapshot, CalendarError> {
        // Batch 8 will connect EventKit here. Do not silently return fake data.
        if cfg!(target_os = "macos") {
            Err(CalendarError::NotImplemented)
        } else {
            Err(CalendarError::UnsupportedPlatform)
        }
    }
}

#[cfg(any(test, feature = "demo-calendar"))]
#[derive(Default)]
pub struct DemoProvider;

#[cfg(any(test, feature = "demo-calendar"))]
impl CalendarProvider for DemoProvider {
    fn load(&mut self) -> Result<Snapshot, CalendarError> {
        use crate::{Event, EventStatus};
        let events = [
            ("01", "Sample day 1", 900, "Demo stand-up", "Work (demo)", "09:00 – 09:30", EventStatus::Past, Some(8), true),
            ("01", "Sample day 1", 1100, "Demo technical review", "Work (demo)", "11:00 – 12:00", EventStatus::Current, Some(5), false),
            ("01", "Sample day 1", 1430, "Demo refinement", "Work (demo)", "14:30 – 15:00", EventStatus::Upcoming, Some(12), true),
            ("02", "Sample day 2", 0, "Demo out of office", "Personal (demo)", "All day", EventStatus::Upcoming, None, false),
            ("02", "Sample day 2", 1000, "Demo stand-up", "Work (demo)", "10:00 – 10:30", EventStatus::Upcoming, Some(8), true),
            ("02", "Sample day 2", 1400, "Demo design review", "Work (demo)", "14:00 – 14:30", EventStatus::Upcoming, Some(4), false),
            ("03", "Sample day 3", 1000, "Demo stand-up", "Work (demo)", "10:00 – 10:30", EventStatus::Upcoming, Some(8), true),
        ].into_iter().map(|(day_key, day_label, order, title, calendar, time, status, attendees, recurring)| Event {
            day_key: day_key.into(), day_label: day_label.into(), order, title: title.into(), calendar: calendar.into(), time: time.into(), status, attendees, recurring,
        }).collect();
        Ok(Snapshot { events, demo: true })
    }
}
