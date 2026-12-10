// The only native boundary: never write calendar data, never log event data.
#import <Foundation/Foundation.h>
#import <EventKit/EventKit.h>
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

// Return a malloc-owned, NUL-terminated UTF-8 JSON array, or NULL on error.
// This function never requests permission; it is called only from a query.
char *agenda_calendar_read(int *status) {
    @autoreleasepool {
        *status = agenda_calendar_status();
        if (*status != OK) return NULL;
        EKEventStore *store = [[EKEventStore alloc] init];
        NSCalendar *calendar = [[NSCalendar alloc] initWithCalendarIdentifier:NSCalendarIdentifierGregorian];
        calendar.timeZone = [NSTimeZone localTimeZone];
        NSDate *now = [NSDate date];
        NSDate *start = [calendar startOfDayForDate:now];
        NSDate *end = [calendar dateByAddingUnit:NSCalendarUnitDay value:7 toDate:start options:0];
        NSDate *tomorrow = [calendar dateByAddingUnit:NSCalendarUnitDay value:1 toDate:start options:0];
        if (!end || !tomorrow) { *status = FAILED; return NULL; }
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
                if ([calendar isDate:visible inSameDayAsDate:start]) {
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
                // Titles and calendar names are the only private free-form fields in this batch.
                NSString *title = event.title ?: @"";
                NSString *name = event.calendar.title ?: @"";
                // Reject oversized native payloads rather than silently dropping events.
                if (title.length > 4096 || name.length > 4096) { *status = FAILED; return NULL; }
                NSUInteger count = event.attendees.count;
                id attendees = count ? @((uint32_t)MIN(count, (NSUInteger)UINT32_MAX)) : (id)[NSNull null];
                [rows addObject:@{
                    @"day_key": [key stringFromDate:visible], @"day_label": dateLabel,
                    @"order": @(event.isAllDay ? INT64_MIN : (int64_t)a.timeIntervalSince1970),
                    @"title": title, @"calendar": name, @"time": timeLabel,
                    @"status": state, @"attendees": attendees, @"recurring": @(event.recurrenceRules.count > 0)
                }];
            }
        }
        NSData *json = [NSJSONSerialization dataWithJSONObject:rows options:0 error:NULL];
        if (!json || json.length > 8 * 1024 * 1024) { *status = FAILED; return NULL; }
        char *result = malloc(json.length + 1);
        if (!result) { *status = FAILED; return NULL; }
        memcpy(result, json.bytes, json.length);
        result[json.length] = '\0';
        return result;
    }
}

void agenda_calendar_free(char *data) { free(data); }
