//! Linux-only FFI; native allocations never cross allocator boundaries.
#![allow(unsafe_code)]

use crate::{CalendarError, CalendarIdentity, MonthEvents, Snapshot};
use std::{ffi::{CStr, c_char, c_int}, ptr::NonNull};

unsafe extern "C" {
    fn agenda_eds_read(status: *mut c_int, days: c_int) -> *mut c_char;
    fn agenda_eds_day(status: *mut c_int, year: c_int, month: c_int, day: c_int) -> *mut c_char;
    fn agenda_eds_month(status: *mut c_int, year: c_int, month: c_int) -> *mut c_char;
    fn agenda_eds_list(status: *mut c_int) -> *mut c_char;
    fn agenda_eds_free(data: *mut c_char);
}

fn status(code: c_int) -> Result<(), CalendarError> {
    match code {
        0 => Ok(()),
        7 => Err(CalendarError::TooManyEvents),
        8 => Err(CalendarError::LinuxCalendarServiceUnavailable),
        9 => Err(CalendarError::LinuxNoCalendars),
        _ => Err(CalendarError::ReadFailed),
    }
}

struct NativeJson(NonNull<c_char>);
impl Drop for NativeJson {
    fn drop(&mut self) {
        // SAFETY: unique buffer allocated by agenda_eds_read.
        unsafe { agenda_eds_free(self.0.as_ptr()) };
    }
}

pub(crate) fn load(days: u8) -> Result<Snapshot, CalendarError> {
    // SAFETY: read_snapshot supplies a writable status pointer and owns the returned buffer.
    read_snapshot(|code| unsafe { agenda_eds_read(code, c_int::from(days)) })
}

pub(crate) fn load_day(year: u32, month: u32, day: u32) -> Result<Snapshot, CalendarError> {
    let year = c_int::try_from(year).map_err(|_| CalendarError::ReadFailed)?;
    let month = c_int::try_from(month).map_err(|_| CalendarError::ReadFailed)?;
    let day = c_int::try_from(day).map_err(|_| CalendarError::ReadFailed)?;
    // SAFETY: read_snapshot supplies a writable status pointer and owns the returned buffer.
    read_snapshot(|code| unsafe { agenda_eds_day(code, year, month, day) })
}

fn read_snapshot(read: impl FnOnce(*mut c_int) -> *mut c_char) -> Result<Snapshot, CalendarError> {
    let mut code = 0;
    // SAFETY: valid status pointer; buffer is NULL or owned NUL-terminated JSON.
    let raw = read(&mut code);
    let json = NonNull::new(raw).map(NativeJson);
    status(code)?;
    let json = json.ok_or(CalendarError::ReadFailed)?;
    // SAFETY: NativeJson owns the buffer throughout decoding.
    let bytes = unsafe { CStr::from_ptr(json.0.as_ptr()) }.to_bytes();
    let snapshot: Snapshot = serde_json::from_slice(bytes).map_err(|_| CalendarError::DecodeFailed)?;
    Ok(snapshot)
}

pub(crate) fn load_month(year: u32, month: u32) -> Result<MonthEvents, CalendarError> {
    let year = c_int::try_from(year).map_err(|_| CalendarError::ReadFailed)?;
    let month = c_int::try_from(month).map_err(|_| CalendarError::ReadFailed)?;
    let mut code = 0;
    // SAFETY: valid status pointer; returned buffer is owned and NUL-terminated.
    let raw = unsafe { agenda_eds_month(&mut code, year, month) };
    let json = NonNull::new(raw).map(NativeJson);
    status(code)?;
    let json = json.ok_or(CalendarError::ReadFailed)?;
    // SAFETY: NativeJson owns the buffer throughout decoding.
    let bytes = unsafe { CStr::from_ptr(json.0.as_ptr()) }.to_bytes();
    serde_json::from_slice(bytes).map_err(|_| CalendarError::DecodeFailed)
}

pub(crate) fn catalogue() -> Result<Vec<CalendarIdentity>, CalendarError> {
    let mut code = 0;
    // SAFETY: valid status pointer and owned NUL-terminated native allocation.
    let raw = unsafe { agenda_eds_list(&mut code) };
    let json = NonNull::new(raw).map(NativeJson);
    status(code)?;
    let json = json.ok_or(CalendarError::ReadFailed)?;
    // SAFETY: NativeJson owns the allocation for the duration of decoding.
    let bytes = unsafe { CStr::from_ptr(json.0.as_ptr()) }.to_bytes();
    let calendars = serde_json::from_slice(bytes).map_err(|_| CalendarError::DecodeFailed)?;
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
        assert_eq!(status(7), Err(CalendarError::TooManyEvents));
        assert_eq!(status(8), Err(CalendarError::LinuxCalendarServiceUnavailable));
        assert_eq!(status(9), Err(CalendarError::LinuxNoCalendars));
        assert_eq!(status(123), Err(CalendarError::ReadFailed));
    }

    #[test]
    fn linux_json_contract_decodes_with_meeting() {
        let event: Event = serde_json::from_str(r#"{"day_key":"2026-12-10","day_label":"Today","order":123,"title":"Example","calendar":"Work","calendar_id":"local-id","time":"10:00 – 11:00","status":"upcoming","attendees":2,"recurring":true,"meeting_candidates":["https://meet.google.com/abc-defg-hij"]}"#).unwrap();
        assert_eq!(event.calendar_id, "local-id");
        assert!(event.recurring);
        assert_eq!(event.attendees, Some(2));
        assert_eq!(event.meeting.unwrap().provider(), crate::meetings::Provider::Meet);
    }
}
