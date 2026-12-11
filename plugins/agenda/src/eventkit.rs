//! Narrow, macOS-only C ABI. Allocation and deallocation use the same adapter.
#![allow(unsafe_code)]

use crate::{CalendarError, CalendarIdentity, MonthEvents, Snapshot};
use std::{ffi::{CStr, c_char, c_int}, ptr::NonNull};

unsafe extern "C" {
    fn agenda_calendar_status() -> c_int;
    fn agenda_calendar_authorize() -> c_int;
    fn agenda_calendar_read(status: *mut c_int, days: c_int) -> *mut c_char;
    fn agenda_calendar_day(status: *mut c_int, year: c_int, month: c_int, day: c_int) -> *mut c_char;
    fn agenda_calendar_month(status: *mut c_int, year: c_int, month: c_int) -> *mut c_char;
    fn agenda_calendar_list(status: *mut c_int) -> *mut c_char;
    fn agenda_calendar_free(data: *mut c_char);
}

fn status(code: c_int) -> Result<(), CalendarError> {
    match code {
        0 => Ok(()),
        1 => Err(CalendarError::NotDetermined),
        2 => Err(CalendarError::Denied),
        3 => Err(CalendarError::Restricted),
        4 => Err(CalendarError::WriteOnly),
        5 => Err(CalendarError::UnsupportedVersion),
        7 => Err(CalendarError::TooManyEvents),
        _ => Err(CalendarError::ReadFailed),
    }
}

pub(crate) fn check_access() -> Result<(), CalendarError> {
    // SAFETY: no arguments or borrowed memory; native function returns a status code.
    status(unsafe { agenda_calendar_status() })
}

pub(crate) fn authorize() -> Result<(), CalendarError> {
    // SAFETY: no arguments; executed only in the explicit helper process.
    status(unsafe { agenda_calendar_authorize() })
}

struct NativeJson(NonNull<c_char>);
impl Drop for NativeJson {
    fn drop(&mut self) {
        // SAFETY: unique pointer allocated by agenda_calendar_read; freed exactly once.
        unsafe { agenda_calendar_free(self.0.as_ptr()) };
    }
}

pub(crate) fn load(days: u8) -> Result<Snapshot, CalendarError> {
    // SAFETY: read_snapshot supplies a writable status pointer and owns the returned buffer.
    read_snapshot(|code| unsafe { agenda_calendar_read(code, c_int::from(days)) })
}

pub(crate) fn load_day(year: u32, month: u32, day: u32) -> Result<Snapshot, CalendarError> {
    let year = c_int::try_from(year).map_err(|_| CalendarError::ReadFailed)?;
    let month = c_int::try_from(month).map_err(|_| CalendarError::ReadFailed)?;
    let day = c_int::try_from(day).map_err(|_| CalendarError::ReadFailed)?;
    // SAFETY: read_snapshot supplies a writable status pointer and owns the returned buffer.
    read_snapshot(|code| unsafe { agenda_calendar_day(code, year, month, day) })
}

fn read_snapshot(read: impl FnOnce(*mut c_int) -> *mut c_char) -> Result<Snapshot, CalendarError> {
    let mut code = 0;
    // SAFETY: valid writable status pointer; returned pointer is either NULL or
    // a malloc-owned NUL-terminated buffer with the native size limit enforced.
    let raw = read(&mut code);
    let json = NonNull::new(raw).map(NativeJson);
    status(code)?;
    let json = json.ok_or(CalendarError::ReadFailed)?;
    // SAFETY: buffer is owned by NativeJson and lives throughout decoding.
    let bytes = unsafe { CStr::from_ptr(json.0.as_ptr()) }.to_bytes();
    let snapshot: Snapshot = serde_json::from_slice(bytes).map_err(|_| CalendarError::DecodeFailed)?;
    check_access()?;
    Ok(snapshot)
}

pub(crate) fn load_month(year: u32, month: u32) -> Result<MonthEvents, CalendarError> {
    let year = c_int::try_from(year).map_err(|_| CalendarError::ReadFailed)?;
    let month = c_int::try_from(month).map_err(|_| CalendarError::ReadFailed)?;
    let mut code = 0;
    // SAFETY: valid status pointer; returned buffer is owned and NUL-terminated.
    let raw = unsafe { agenda_calendar_month(&mut code, year, month) };
    let json = NonNull::new(raw).map(NativeJson);
    status(code)?;
    let json = json.ok_or(CalendarError::ReadFailed)?;
    // SAFETY: NativeJson owns the buffer throughout decoding.
    let bytes = unsafe { CStr::from_ptr(json.0.as_ptr()) }.to_bytes();
    let events = serde_json::from_slice(bytes).map_err(|_| CalendarError::DecodeFailed)?;
    check_access()?;
    Ok(events)
}

pub(crate) fn catalogue() -> Result<Vec<CalendarIdentity>, CalendarError> {
    let mut code = 0;
    // SAFETY: valid status pointer and owned NUL-terminated native allocation.
    let raw = unsafe { agenda_calendar_list(&mut code) };
    let json = NonNull::new(raw).map(NativeJson);
    status(code)?;
    let json = json.ok_or(CalendarError::ReadFailed)?;
    // SAFETY: NativeJson owns the allocation for the duration of decoding.
    let bytes = unsafe { CStr::from_ptr(json.0.as_ptr()) }.to_bytes();
    let calendars = serde_json::from_slice(bytes).map_err(|_| CalendarError::DecodeFailed)?;
    check_access()?;
    Ok(calendars)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Event;

    #[test]
    fn catalogue_and_snapshot_json_contract() {
        let catalogue: Vec<CalendarIdentity> = serde_json::from_str(r#"[{"id":"stable-id","name":"Empty calendar"}]"#).unwrap();
        let snapshot: Snapshot = serde_json::from_str(r#"{"events":[],"calendars":[{"id":"stable-id","name":"Empty calendar"}]}"#).unwrap();
        assert_eq!(snapshot.calendars, catalogue);
        assert_eq!(catalogue[0].source, None);
        let sourced: Vec<CalendarIdentity> = serde_json::from_str(r#"[{"id":"stable-id","name":"Calendar","source":"Work"}]"#).unwrap();
        assert_eq!(sourced[0].source.as_deref(), Some("Work"));
        assert!(snapshot.events.is_empty());
        assert!(!snapshot.demo);
    }

    #[test]
    fn native_status_mapping_is_fail_closed() {
        assert_eq!(status(0), Ok(()));
        assert_eq!(status(1), Err(CalendarError::NotDetermined));
        assert_eq!(status(2), Err(CalendarError::Denied));
        assert_eq!(status(3), Err(CalendarError::Restricted));
        assert_eq!(status(4), Err(CalendarError::WriteOnly));
        assert_eq!(status(5), Err(CalendarError::UnsupportedVersion));
        assert_eq!(status(7), Err(CalendarError::TooManyEvents));
        assert_eq!(status(123), Err(CalendarError::ReadFailed));
    }

    #[test]
    fn native_json_contract_decodes_without_calendar_access() {
        let event: Event = serde_json::from_str(r#"{"day_key":"2026-12-10","day_label":"Today","order":123,"title":"Example","calendar":"Example calendar","time":"10:00 – 11:00","status":"upcoming","attendees":null,"recurring":false,"meeting_candidates":["https://example.org/meeting","https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc/0?context=%7B%7D","https://zoom.us/j/123"]}"#).unwrap();
        assert_eq!(event.status, crate::EventStatus::Upcoming);
        assert_eq!(event.attendees, None);
        let meeting = event.meeting.unwrap();
        assert_eq!(meeting.provider(), crate::meetings::Provider::Teams);
        assert_eq!(meeting.url(), "https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc/0?context=%7B%7D");
    }
}
