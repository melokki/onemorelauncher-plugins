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
        puts("EventKit recurrence JSON regression test passed.");
        return 0;
    }
}
