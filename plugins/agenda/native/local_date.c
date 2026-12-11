/* Local civil date only. No calendar service, permission or event access. */
#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <time.h>

uint32_t agenda_local_date(void) {
    time_t now = time(NULL);
    struct tm local;
    if (now == (time_t)-1 || localtime_r(&now, &local) == NULL ||
        local.tm_year < -1899 || local.tm_year > 8099 ||
        local.tm_mon < 0 || local.tm_mon > 11 ||
        local.tm_mday < 1 || local.tm_mday > 31) {
        return 0;
    }
    return (uint32_t)(local.tm_year + 1900) * 10000u +
           (uint32_t)(local.tm_mon + 1) * 100u + (uint32_t)local.tm_mday;
}
