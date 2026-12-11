// Standalone native regression test; does not instantiate EKEventStore.
#import "eventkit.m"
#import <CoreFoundation/CoreFoundation.h>
#include <stdio.h>

int main(void) {
    @autoreleasepool {
        NSArray *flags = @[recurrence_flag(0), recurrence_flag(1), recurrence_flag(3)];
        NSData *data = [NSJSONSerialization dataWithJSONObject:flags options:0 error:NULL];
        NSArray *decoded = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
        if (decoded.count != 3) return 1;
        for (NSUInteger i = 0; i < decoded.count; i++) {
            NSNumber *value = decoded[i];
            if (CFGetTypeID((__bridge CFTypeRef)value) != CFBooleanGetTypeID() ||
                value.boolValue != (i != 0)) {
                fputs("Recurrence JSON must contain true/false, not integers.\n", stderr);
                return 1;
            }
        }
        NSColor *sample = [NSColor colorWithSRGBRed:1 green:0.5 blue:0 alpha:1];
        if (![calendar_color(sample) isEqual:@"#ff8000"] || calendar_color(nil) != [NSNull null]) {
            fputs("Calendar colour must be bounded sRGB or null.\n", stderr);
            return 1;
        }
        NSCalendar *calendar = [[NSCalendar alloc] initWithCalendarIdentifier:NSCalendarIdentifierGregorian];
        calendar.timeZone = [NSTimeZone timeZoneWithName:@"Europe/Bucharest"];
        NSDateComponents *date = [[NSDateComponents alloc] init];
        date.year = 2026; date.month = 3; date.day = 28;
        NSDate *first = [calendar dateFromComponents:date];
        NSDate *end = [calendar dateByAddingUnit:NSCalendarUnitDay value:2 toDate:first options:0];
        NSDate *last = last_visible_day(calendar, first, end);
        if ([calendar component:NSCalendarUnitDay fromDate:last] != 29 ||
            ![last_visible_day(calendar, first, first) isEqualToDate:first]) {
            fputs("Exclusive midnight end must not mark the following day.\n", stderr);
            return 1;
        }
        NSDate *spring = civil_start(calendar, 2026, 3, 29);
        NSDate *spring_end = [calendar dateByAddingUnit:NSCalendarUnitDay value:1 toDate:spring options:0];
        NSDate *fall = civil_start(calendar, 2026, 10, 25);
        NSDate *fall_end = [calendar dateByAddingUnit:NSCalendarUnitDay value:1 toDate:fall options:0];
        if (!spring || !spring_end || !fall || !fall_end ||
            [spring_end timeIntervalSinceDate:spring] != 23 * 3600 ||
            [fall_end timeIntervalSinceDate:fall] != 25 * 3600 ||
            civil_start(calendar, 2026, 2, 29) != nil || civil_start(calendar, 2024, 2, 29) == nil) {
            fputs("Civil-day bounds must respect local DST and reject invalid dates.\n", stderr);
            return 1;
        }
        puts("EventKit recurrence, colour and date-span regression tests passed.");
        return 0;
    }
}
