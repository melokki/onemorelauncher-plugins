//! OS adapters belong to the plugin, never the launcher.
use crate::{CalendarError, CalendarIdentity, MonthEvents, Snapshot};

pub trait CalendarProvider {
    fn check_access(&self) -> Result<(), CalendarError> { Ok(()) }
    fn request_access(&mut self) -> Result<(), CalendarError> { Err(CalendarError::UnsupportedPlatform) }
    fn open_settings(&mut self) -> Result<(), CalendarError> { Err(CalendarError::UnsupportedPlatform) }
    fn load(&mut self, days: u8) -> Result<Snapshot, CalendarError>;
    fn load_day(&mut self, _year: u32, _month: u32, _day: u32) -> Result<Snapshot, CalendarError> {
        Err(CalendarError::UnsupportedPlatform)
    }
    fn load_month(&mut self, _year: u32, _month: u32) -> Result<MonthEvents, CalendarError> {
        Err(CalendarError::UnsupportedPlatform)
    }
    fn catalogue(&mut self, days: u8) -> Result<(Vec<CalendarIdentity>, bool), CalendarError> {
        let snapshot = self.load(days)?;
        let calendars = crate::presentation::calendar_names(&snapshot).into_iter().map(|(id, name)| CalendarIdentity { id, name, source: None }).collect();
        Ok((calendars, snapshot.demo))
    }
}

#[derive(Default)]
pub struct NativeProvider;

impl CalendarProvider for NativeProvider {
    fn check_access(&self) -> Result<(), CalendarError> {
        #[cfg(target_os = "macos")]
        { crate::eventkit::check_access() }
        #[cfg(agenda_eds)]
        { Ok(()) } // Desktop service access is checked during the native read.
        #[cfg(all(target_os = "linux", not(agenda_eds)))]
        { Err(CalendarError::LinuxDependenciesMissing) }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        { Err(CalendarError::UnsupportedPlatform) }
    }

    fn load(&mut self, days: u8) -> Result<Snapshot, CalendarError> {
        #[cfg(target_os = "macos")]
        { crate::eventkit::load(days) }
        #[cfg(agenda_eds)]
        { crate::eds::load(days) }
        #[cfg(all(target_os = "linux", not(agenda_eds)))]
        { let _ = days; Err(CalendarError::LinuxDependenciesMissing) }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        { let _ = days; Err(CalendarError::UnsupportedPlatform) }
    }

    fn load_day(&mut self, year: u32, month: u32, day: u32) -> Result<Snapshot, CalendarError> {
        #[cfg(target_os = "macos")]
        { crate::eventkit::load_day(year, month, day) }
        #[cfg(agenda_eds)]
        { crate::eds::load_day(year, month, day) }
        #[cfg(all(target_os = "linux", not(agenda_eds)))]
        { let _ = (year, month, day); Err(CalendarError::LinuxDependenciesMissing) }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        { let _ = (year, month, day); Err(CalendarError::UnsupportedPlatform) }
    }

    fn load_month(&mut self, year: u32, month: u32) -> Result<MonthEvents, CalendarError> {
        #[cfg(target_os = "macos")]
        { crate::eventkit::load_month(year, month) }
        #[cfg(agenda_eds)]
        { crate::eds::load_month(year, month) }
        #[cfg(all(target_os = "linux", not(agenda_eds)))]
        { let _ = (year, month); Err(CalendarError::LinuxDependenciesMissing) }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        { let _ = (year, month); Err(CalendarError::UnsupportedPlatform) }
    }

    fn catalogue(&mut self, _days: u8) -> Result<(Vec<CalendarIdentity>, bool), CalendarError> {
        #[cfg(target_os = "macos")]
        { crate::eventkit::catalogue().map(|calendars| (calendars, false)) }
        #[cfg(agenda_eds)]
        { crate::eds::catalogue().map(|calendars| (calendars, false)) }
        #[cfg(all(target_os = "linux", not(agenda_eds)))]
        { Err(CalendarError::LinuxDependenciesMissing) }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        { Err(CalendarError::UnsupportedPlatform) }
    }

    fn open_settings(&mut self) -> Result<(), CalendarError> {
        #[cfg(target_os = "macos")]
        {
            // Fixed destination only; never use calendar content as a command argument.
            let status = std::process::Command::new("/usr/bin/open")
                .args(["-b", "com.apple.systempreferences"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status().map_err(|_| CalendarError::ReadFailed)?;
            if status.success() { Ok(()) } else { Err(CalendarError::ReadFailed) }
        }
        #[cfg(not(target_os = "macos"))]
        { Err(CalendarError::UnsupportedPlatform) }
    }

    fn request_access(&mut self) -> Result<(), CalendarError> {
        #[cfg(target_os = "macos")]
        {
            use std::process::{Command, Stdio};
            match self.check_access() {
                Ok(()) => return Ok(()),
                Err(reason) if reason.can_request() => {},
                Err(reason) => return Err(reason),
            }
            // The helper has no protocol socket or calendar data. It may outlive
            // the foreground session while the OS prompt is visible (120s max).
            let exe = std::env::current_exe().map_err(|_| CalendarError::ReadFailed)?;
            let mut child = Command::new(exe).arg("--authorize-calendar")
                .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
                .spawn().map_err(|_| CalendarError::ReadFailed)?;
            // Reap while the session is alive; otherwise the OS reaps the helper.
            drop(std::thread::spawn(move || { let _ = child.wait(); }));
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        { Err(CalendarError::UnsupportedPlatform) }
    }
}

#[cfg(any(test, feature = "demo-calendar"))]
#[derive(Default)]
pub struct DemoProvider;

#[cfg(any(test, feature = "demo-calendar"))]
impl CalendarProvider for DemoProvider {
    fn load_day(&mut self, year: u32, month: u32, day: u32) -> Result<Snapshot, CalendarError> {
        let mut snapshot = self.load(3)?;
        // Match the demo month's two overlapping spans, never real calendars.
        snapshot.events.retain(|event| (2..=4).contains(&day) && event.calendar_id == "Work (demo)" && event.day_key == "01"
            || (4..=5).contains(&day) && event.calendar_id == "Personal (demo)" && event.day_key == "02");
        for event in &mut snapshot.events {
            event.day_key = format!("{year:04}-{month:02}-{day:02}");
            event.day_label.clone_from(&event.day_key);
        }
        snapshot.calendars = self.load_month(year, month)?.calendars;
        Ok(snapshot)
    }

    fn load_month(&mut self, year: u32, month: u32) -> Result<MonthEvents, CalendarError> {
        let spans = [
            (2, 4, "Work (demo)", "#e69155", false, "Demo stand-up", "09:00 – 09:30", 900, true),
            (2, 4, "Work (demo)", "#e69155", false, "Demo technical review", "11:00 – 12:00", 1100, false),
            (2, 4, "Work (demo)", "#e69155", false, "Demo refinement", "14:30 – 15:00", 1430, false),
            (4, 5, "Personal (demo)", "#7fa8d5", true, "Demo out of office", "All day", i64::MIN, false),
        ].into_iter().map(|(first, last, id, color, all_day, title, time, order, past)| crate::MonthSpan {
                first: format!("{year:04}-{month:02}-{first:02}"),
                last: format!("{year:04}-{month:02}-{last:02}"), calendar_id: id.into(),
                calendar_color: Some(color.into()), all_day, past, title: title.into(), time: time.into(), order,
            }).collect();
        let calendars = ["Work (demo)", "Personal (demo)"].into_iter().map(|id| CalendarIdentity {
            id: id.into(), name: id.into(), source: None,
        }).collect();
        Ok(MonthEvents { spans, calendars, demo: true })
    }

    fn load(&mut self, days: u8) -> Result<Snapshot, CalendarError> {
        use crate::{Event, EventStatus};
        let events = [
            ("01", "Sample day 1", 900, "Demo stand-up", "Work (demo)", "09:00 – 09:30", EventStatus::Past, Some(8), true),
            ("01", "Sample day 1", 1100, "Demo technical review", "Work (demo)", "11:00 – 12:00", EventStatus::Current, Some(5), false),
            ("01", "Sample day 1", 1430, "Demo refinement", "Work (demo)", "14:30 – 15:00", EventStatus::Upcoming, Some(12), true),
            ("02", "Sample day 2", 0, "Demo out of office", "Personal (demo)", "All day", EventStatus::Upcoming, None, false),
            ("02", "Sample day 2", 1000, "Demo stand-up", "Work (demo)", "10:00 – 10:30", EventStatus::Upcoming, Some(8), true),
            ("02", "Sample day 2", 1400, "Demo design review", "Work (demo)", "14:00 – 14:30", EventStatus::Upcoming, Some(4), false),
            ("03", "Sample day 3", 1000, "Demo stand-up", "Work (demo)", "10:00 – 10:30", EventStatus::Upcoming, Some(8), true),
        ].into_iter().filter(|(day_key, ..)| day_key.parse::<u8>().is_ok_and(|day| day <= days)).map(|(day_key, day_label, order, title, calendar, time, status, attendees, recurring)| Event {
            day_key: day_key.into(), day_label: day_label.into(), order, title: title.into(), calendar: calendar.into(), calendar_id: calendar.into(), calendar_color: Some(if calendar.starts_with("Work") { "#e69155" } else { "#7fa8d5" }.into()), time: time.into(), status, attendees, recurring, meeting: None,
        }).collect();
        Ok(Snapshot { events, calendars: Vec::new(), demo: true })
    }
}

/// Explicit command-line entry point; never used by protocol query handling.
#[cfg(target_os = "macos")]
pub fn authorize_calendar() -> Result<(), CalendarError> {
    crate::eventkit::authorize()
}
