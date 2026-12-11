// The only native boundary: never write calendar data, never log event data.
#import <Foundation/Foundation.h>
#import <EventKit/EventKit.h>
#import <AppKit/AppKit.h>
#include <math.h>
#import <dispatch/dispatch.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// Stable private ABI status codes (not EventKit's enum values).
enum { OK = 0, NOT_REQUESTED = 1, DENIED = 2, RESTRICTED = 3,
       WRITE_ONLY = 4, UNSUPPORTED = 5, FAILED = 6, TOO_MANY = 7 };

int agenda_calendar_status(void) {
    @autoreleasepool {
        if (@available(macOS 14.0, *)) {
            switch ([EKEventStore authorizationStatusForEntityType:EKEntityTypeEvent]) {
                case EKAuthorizationStatusFullAccess: return OK;
                case EKAuthorizationStatusNotDetermined: return NOT_REQUESTED;
                case EKAuthorizationStatusDenied: return DENIED;
                case EKAuthorizationStatusRestricted: return RESTRICTED;
                case EKAuthorizationStatusWriteOnly: return WRITE_ONLY;
                default: return FAILED;
            }
        }
        return UNSUPPORTED;
    }
}

// Used only in the explicitly invoked, independent permission helper process.
int agenda_calendar_authorize(void) {
    @autoreleasepool {
        int status = agenda_calendar_status();
        if (status != NOT_REQUESTED && status != WRITE_ONLY) return status;
        if (@available(macOS 14.0, *)) {
            EKEventStore *store = [[EKEventStore alloc] init];
            dispatch_semaphore_t finished = dispatch_semaphore_create(0);
            [store requestFullAccessToEventsWithCompletion:^(BOOL granted, NSError *error) {
                (void)granted;
                (void)error;
                dispatch_semaphore_signal(finished);
            }];
            // Keep the main run loop responsive while awaiting the OS prompt.
            NSTimeInterval deadline = [NSProcessInfo processInfo].systemUptime + 120.0;
            while (dispatch_semaphore_wait(finished, dispatch_time(DISPATCH_TIME_NOW, 100 * NSEC_PER_MSEC)) != 0) {
                if ([NSProcessInfo processInfo].systemUptime >= deadline) return FAILED;
                @autoreleasepool {
                    [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.1]];
                }
            }
            return agenda_calendar_status();
        }
        return UNSUPPORTED;
    }
}

// Keep only bounded URL candidates across the FFI boundary, not notes or
// locations. Rust validates destinations before retaining a meeting target.
static void append_candidates(NSMutableArray<NSString *> *candidates, NSRegularExpression *regex, NSString *text) {
    if (!text.length) return;
    NSUInteger length = MIN(text.length, (NSUInteger)262144);
    __block NSUInteger accepted = 0;
    [regex enumerateMatchesInString:text options:0 range:NSMakeRange(0, length)
        usingBlock:^(NSTextCheckingResult *match, NSMatchingFlags flags, BOOL *stop) {
            (void)flags;
            if (!match) return;
            if (accepted >= 16) { *stop = YES; return; }
            // Never retain a partial candidate at the bounded scan boundary.
            if (NSMaxRange(match.range) == length && length < text.length) return;
            if (match.range.length > 8192) return;
            NSString *url = [text substringWithRange:match.range];
            // Invitations may be HTML or plain prose. Decode HTML ampersands,
            // preserving the remaining opaque path and query. Remove a closing
            // parenthesis only if the URL was explicitly enclosed in prose.
            url = [url stringByReplacingOccurrencesOfString:@"&amp;" withString:@"&" options:NSCaseInsensitiveSearch range:NSMakeRange(0, url.length)];
            if (match.range.location > 0 && [text characterAtIndex:match.range.location - 1] == '(' && [url hasSuffix:@")"]) {
                url = [url substringToIndex:url.length - 1];
            }
            if (url.length && url.length <= 8192 && ![candidates containsObject:url]) {
                [candidates addObject:url];
                accepted++;
            }
        }];
}

// Relational expressions in Objective-C have C int type. Boxing one
// directly produces an NSNumber integer, not a JSON boolean.
static NSNumber *recurrence_flag(NSUInteger rule_count) {
    return rule_count > 0 ? @YES : @NO;
}

// Return a malloc-owned, NUL-terminated UTF-8 JSON array, or NULL on error.
// This function never requests permission; it is called only from a query.
static id calendar_color(NSColor *color) {
    NSColor *rgb = [color colorUsingColorSpace:[NSColorSpace sRGBColorSpace]];
    if (!rgb) return [NSNull null];
    CGFloat r = rgb.redComponent, g = rgb.greenComponent, b = rgb.blueComponent;
    if (!isfinite(r) || !isfinite(g) || !isfinite(b)) return [NSNull null];
    return [NSString stringWithFormat:@"#%02x%02x%02x",
            (unsigned)round(fmax(0, fmin(1, r)) * 255),
            (unsigned)round(fmax(0, fmin(1, g)) * 255),
            (unsigned)round(fmax(0, fmin(1, b)) * 255)];
}

static NSArray *calendar_catalogue(EKEventStore *store) {
    NSArray<EKCalendar *> *calendars = [store calendarsForEntityType:EKEntityTypeEvent];
    if (!calendars || calendars.count > 4096) return nil;
    NSMutableArray *rows = [NSMutableArray arrayWithCapacity:calendars.count];
    for (EKCalendar *calendar in calendars) {
        NSString *identifier = calendar.calendarIdentifier ?: @"";
        NSString *name = calendar.title ?: @"";
        if (identifier.length > 4096 || name.length > 4096) return nil;
        NSString *source = calendar.source.title ?: @"";
        // Source metadata is optional; do not fail event retrieval because of it.
        if (source.length > 4096) source = @"";
        [rows addObject:@{ @"id": identifier, @"name": name, @"source": source }];
    }
    return rows;
}

static char *encode_json(id object, int *status) {
    NSData *json = [NSJSONSerialization dataWithJSONObject:object options:0 error:NULL];
    if (!json || json.length > 8 * 1024 * 1024) { *status = FAILED; return NULL; }
    char *result = malloc(json.length + 1);
    if (!result) { *status = FAILED; return NULL; }
    memcpy(result, json.bytes, json.length);
    result[json.length] = '\0';
    return result;
}

char *agenda_calendar_list(int *status) {
    @autoreleasepool {
        *status = agenda_calendar_status();
        if (*status != OK) return NULL;
        EKEventStore *store = [[EKEventStore alloc] init];
        NSArray *rows = calendar_catalogue(store);
        if (!rows) { *status = FAILED; return NULL; }
        return encode_json(rows, status);
    }
}

/* Local civil date, validated against Foundation's normalization. */
static NSDate *civil_start(NSCalendar *calendar, int year, int month, int date) {
    if (year < 1 || year > 9999 || month < 1 || month > 12 || date < 1 || date > 31) return nil;
    NSDateComponents *components = [[NSDateComponents alloc] init];
    components.year = year; components.month = month; components.day = date;
    NSDate *anchor = [calendar dateFromComponents:components];
    if (!anchor) return nil;
    NSDateComponents *actual = [calendar components:NSCalendarUnitYear | NSCalendarUnitMonth | NSCalendarUnitDay fromDate:anchor];
    if (actual.year != year || actual.month != month || actual.day != date) return nil;
    return [calendar startOfDayForDate:anchor];
}

static char *read_range(int *status, int days, int year, int month, int date) {
    @autoreleasepool {
        *status = agenda_calendar_status();
        if (*status != OK) return NULL;
        if (days < 1 || days > 30) { *status = FAILED; return NULL; }
        EKEventStore *store = [[EKEventStore alloc] init];
        NSCalendar *calendar = [[NSCalendar alloc] initWithCalendarIdentifier:NSCalendarIdentifierGregorian];
        calendar.timeZone = [NSTimeZone localTimeZone];
        NSDate *now = [NSDate date];
        NSDate *today = [calendar startOfDayForDate:now];
        NSDate *start = today;
        if (year != 0) {
            start = civil_start(calendar, year, month, date);
            if (!start) { *status = FAILED; return NULL; }
        }
        NSDate *end = [calendar dateByAddingUnit:NSCalendarUnitDay value:days toDate:start options:0];
        NSDate *tomorrow = [calendar dateByAddingUnit:NSCalendarUnitDay value:1 toDate:today options:0];
        if (!end || !tomorrow) { *status = FAILED; return NULL; }
        end = [calendar startOfDayForDate:end];
        NSPredicate *predicate = [store predicateForEventsWithStartDate:start endDate:end calendars:nil];
        NSArray<EKEvent *> *events = [store eventsMatchingPredicate:predicate];
        if (!events) { *status = FAILED; return NULL; }
        if (events.count > 4096) { *status = TOO_MANY; return NULL; }
        NSDateFormatter *key = [[NSDateFormatter alloc] init];
        key.locale = [NSLocale localeWithLocaleIdentifier:@"en_US_POSIX"];
        key.calendar = calendar;
        key.timeZone = calendar.timeZone;
        key.dateFormat = @"yyyy-MM-dd";
        NSDateFormatter *day = [[NSDateFormatter alloc] init];
        day.calendar = calendar;
        day.timeZone = calendar.timeZone;
        [day setLocalizedDateFormatFromTemplate:@"EEE MMM d"];
        NSDateFormatter *time = [[NSDateFormatter alloc] init];
        time.locale = key.locale;
        time.calendar = calendar;
        time.timeZone = calendar.timeZone;
        time.dateFormat = @"HH:mm";
        NSRegularExpression *linkRegex = [NSRegularExpression regularExpressionWithPattern:@"(?<![A-Za-z0-9+.-])https://[^\\s<>\"']+" options:NSRegularExpressionCaseInsensitive error:NULL];
        if (!linkRegex) { *status = FAILED; return NULL; }
        NSUInteger candidateBytes = 0;
        NSMutableArray *rows = [NSMutableArray arrayWithCapacity:events.count];
        for (EKEvent *event in events) {
            @autoreleasepool {
                NSDate *a = event.startDate;
                NSDate *b = event.endDate;
                if (!a || !b || [b compare:a] == NSOrderedAscending ||
                    [a compare:end] != NSOrderedAscending || ([b compare:start] != NSOrderedDescending && [a compare:start] == NSOrderedAscending) ||
                    event.status == EKEventStatusCanceled) continue;
                // Show overlapping multi-day events once, under their first visible day.
                NSDate *visible = [a compare:start] == NSOrderedAscending ? start : a;
                NSString *dateLabel = [day stringFromDate:visible];
                if ([calendar isDate:visible inSameDayAsDate:today]) {
                    dateLabel = [@"Today · " stringByAppendingString:dateLabel];
                } else if ([calendar isDate:visible inSameDayAsDate:tomorrow]) {
                    dateLabel = [@"Tomorrow · " stringByAppendingString:dateLabel];
                }
                NSString *timeLabel;
                if (event.isAllDay) {
                    timeLabel = @"All day";
                } else if (![calendar isDate:a inSameDayAsDate:b]) {
                    timeLabel = [NSString stringWithFormat:@"%@ %@ – %@ %@", [key stringFromDate:a],
                                 [time stringFromDate:a], [key stringFromDate:b], [time stringFromDate:b]];
                } else {
                    timeLabel = [NSString stringWithFormat:@"%@ – %@", [time stringFromDate:a], [time stringFromDate:b]];
                }
                NSString *state = [b compare:now] != NSOrderedDescending ? @"past" :
                                  ([a compare:now] == NSOrderedDescending ? @"upcoming" : @"current");
                // Do not export raw invitation notes or locations.
                NSString *title = event.title ?: @"";
                NSString *name = event.calendar.title ?: @"";
                NSString *calendarID = event.calendar.calendarIdentifier ?: @"";
                // Reject oversized native payloads rather than silently dropping events.
                if (title.length > 4096 || name.length > 4096 || calendarID.length > 4096) { *status = FAILED; return NULL; }
                NSUInteger count = event.attendees.count;
                id attendees = count ? @((uint32_t)MIN(count, (NSUInteger)UINT32_MAX)) : (id)[NSNull null];
                NSMutableArray<NSString *> *candidates = [NSMutableArray array];
                NSString *explicitURL = event.URL.absoluteString;
                if (explicitURL.length && explicitURL.length <= 8192) [candidates addObject:explicitURL];
                append_candidates(candidates, linkRegex, event.location);
                append_candidates(candidates, linkRegex, event.notes);
                for (NSString *candidate in candidates) {
                    candidateBytes += [candidate lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
                }
                // Bound aggregate candidate memory as well as serialized payload.
                if (candidateBytes > 4 * 1024 * 1024) { *status = FAILED; return NULL; }
                [rows addObject:@{
                    @"day_key": [key stringFromDate:visible], @"day_label": dateLabel,
                    @"order": @(event.isAllDay ? INT64_MIN : (int64_t)a.timeIntervalSince1970),
                    @"title": title, @"calendar": name, @"calendar_id": calendarID, @"calendar_color": calendar_color(event.calendar.color), @"time": timeLabel,
                    @"status": state, @"attendees": attendees, @"recurring": recurrence_flag(event.recurrenceRules.count),
                    @"meeting_candidates": candidates
                }];
            }
        }
        NSArray *calendars = calendar_catalogue(store);
        if (!calendars) { *status = FAILED; return NULL; }
        return encode_json(@{ @"events": rows, @"calendars": calendars }, status);
    }
}

// End is exclusive. A zero-duration event still marks its own day.
char *agenda_calendar_read(int *status, int days) { return read_range(status, days, 0, 0, 0); }

char *agenda_calendar_day(int *status, int year, int month, int day) {
    if (year < 1) { *status = FAILED; return NULL; }
    return read_range(status, 1, year, month, day);
}

static NSDate *last_visible_day(NSCalendar *calendar, NSDate *first, NSDate *end) {
    if ([end compare:first] == NSOrderedDescending && [end isEqualToDate:[calendar startOfDayForDate:end]]) {
        return [end dateByAddingTimeInterval:-1];
    }
    return end;
}

// A separate month-range query retains titles and times, but no attendees or invitation links.
char *agenda_calendar_month(int *status, int year, int month) {
    @autoreleasepool {
        *status = agenda_calendar_status();
        if (*status != OK) return NULL;
        if (year < 1 || year > 9999 || month < 1 || month > 12 || (year == 9999 && month == 12)) {
            *status = FAILED; return NULL;
        }
        NSCalendar *calendar = [[NSCalendar alloc] initWithCalendarIdentifier:NSCalendarIdentifierGregorian];
        calendar.timeZone = [NSTimeZone localTimeZone];
        NSDateComponents *components = [[NSDateComponents alloc] init];
        components.year = year; components.month = month; components.day = 1;
        NSDate *anchor = [calendar dateFromComponents:components];
        NSDate *start = anchor ? [calendar startOfDayForDate:anchor] : nil;
        NSDate *end = start ? [calendar dateByAddingUnit:NSCalendarUnitMonth value:1 toDate:start options:0] : nil;
        if (!start || !end) { *status = FAILED; return NULL; }
        // Normalize the next month's boundary independently (DST at midnight).
        end = [calendar startOfDayForDate:end];
        EKEventStore *store = [[EKEventStore alloc] init];
        NSArray *calendars = calendar_catalogue(store);
        NSArray<EKEvent *> *events = [store eventsMatchingPredicate:
            [store predicateForEventsWithStartDate:start endDate:end calendars:nil]];
        if (!calendars || !events) { *status = FAILED; return NULL; }
        if (events.count > 4096) { *status = TOO_MANY; return NULL; }
        NSDateFormatter *key = [[NSDateFormatter alloc] init];
        key.locale = [NSLocale localeWithLocaleIdentifier:@"en_US_POSIX"];
        key.calendar = calendar; key.timeZone = calendar.timeZone; key.dateFormat = @"yyyy-MM-dd";
        NSDateFormatter *time = [[NSDateFormatter alloc] init];
        time.locale = key.locale; time.calendar = calendar; time.timeZone = calendar.timeZone; time.dateFormat = @"HH:mm";
        NSDate *now = [NSDate date];
        NSMutableArray *spans = [NSMutableArray arrayWithCapacity:events.count];
        NSUInteger bytes = 0;
        for (EKEvent *event in events) {
            @autoreleasepool {
                NSDate *a = event.startDate, *b = event.endDate;
                if (!a || !b || [b compare:a] == NSOrderedAscending || event.status == EKEventStatusCanceled ||
                    [a compare:end] != NSOrderedAscending || ([a compare:start] == NSOrderedAscending && [b compare:start] != NSOrderedDescending)) continue;
                NSDate *first = [a compare:start] == NSOrderedAscending ? start : a;
                NSDate *last = [b compare:end] == NSOrderedDescending ? end : b;
                last = last_visible_day(calendar, first, last);
                NSString *identifier = event.calendar.calendarIdentifier;
                if (!identifier.length || identifier.length > 4096) { *status = FAILED; return NULL; }
                NSString *title = event.title ?: @"";
                if (title.length > 4096) { *status = FAILED; return NULL; }
                NSString *timeLabel = event.isAllDay ? @"All day" :
                    (![calendar isDate:a inSameDayAsDate:b] ? @"Multi-day" :
                    [NSString stringWithFormat:@"%@ – %@", [time stringFromDate:a], [time stringFromDate:b]]);
                bytes += [identifier lengthOfBytesUsingEncoding:NSUTF8StringEncoding] + [title lengthOfBytesUsingEncoding:NSUTF8StringEncoding] + 256;
                if (bytes > 8 * 1024 * 1024) { *status = FAILED; return NULL; }
                [spans addObject:@{ @"first": [key stringFromDate:first], @"last": [key stringFromDate:last],
                    @"calendar_id": identifier, @"calendar_color": calendar_color(event.calendar.color),
                    @"title": title, @"time": timeLabel, @"order": @(event.isAllDay ? INT64_MIN : (int64_t)a.timeIntervalSince1970),
                    @"all_day": event.isAllDay ? @YES : @NO,
                    @"past": [b compare:now] != NSOrderedDescending ? @YES : @NO }];
            }
        }
        return encode_json(@{ @"spans": spans, @"calendars": calendars }, status);
    }
}

void agenda_calendar_free(char *data) { free(data); }
