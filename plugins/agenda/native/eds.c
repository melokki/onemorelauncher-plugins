/* Read-only adapter for Evolution Data Server (libecal 2.0). */
#include <libecal/libecal.h>
#include <libedataserver/libedataserver.h>
#include <json-glib/json-glib.h>
#include <time.h>
#include <string.h>

#define MAX_EVENTS 4096
#define MAX_JSON (8u * 1024u * 1024u)
#define MAX_CANDIDATES (4u * 1024u * 1024u)
enum { OK = 0, FAILED = 6, TOO_MANY = 7, NO_SERVICE = 8, NO_CALENDARS = 9 };

typedef struct {
    JsonBuilder *json;
    GRegex *links;
    GDateTime *today, *tomorrow, *end, *now;
    const gchar *calendar, *calendar_id, *calendar_color;
    guint count;
    gsize candidate_bytes, metadata_bytes;
    int status;
    gboolean month_only;
    gboolean day_only;
} Scan;

static void string_field(JsonBuilder *b, const gchar *key, const gchar *value) {
    json_builder_set_member_name(b, key);
    json_builder_add_string_value(b, value ? value : "");
}

/* DATE and floating values must keep their local wall-clock date/time. */
static GDateTime *local_time(ICalTime *t, gboolean all_day) {
    if (!t || !i_cal_time_is_valid_time(t) || i_cal_time_is_null_time(t)) return NULL;
    ICalTimezone *zone = i_cal_time_is_utc(t) ? i_cal_timezone_get_utc_timezone() : i_cal_time_get_timezone(t);
    if (all_day || !zone) {
        return g_date_time_new_local(i_cal_time_get_year(t), i_cal_time_get_month(t),
            i_cal_time_get_day(t), all_day ? 0 : i_cal_time_get_hour(t),
            all_day ? 0 : i_cal_time_get_minute(t), all_day ? 0 : i_cal_time_get_second(t));
    }
    return g_date_time_new_from_unix_local(i_cal_time_as_timet_with_zone(t, zone));
}

static void candidates(Scan *s, const gchar *text) {
    if (!text || s->status != OK) return;
    /* Bound work; skip incomplete trailing matches rather than truncate a URL. */
    gsize len = strlen(text);
    if (len > 262144 || !g_utf8_validate(text, -1, NULL)) return;
    GMatchInfo *match = NULL;
    g_regex_match(s->links, text, 0, &match);
    for (guint n = 0; n < 16 && g_match_info_matches(match); ++n) {
        gchar *raw = g_match_info_fetch(match, 0);
        if (raw && strlen(raw) <= 8192) {
            GString *url = g_string_new(raw);
            g_string_replace(url, "&amp;", "&", 0);
            while (url->len && strchr(".,;!", url->str[url->len - 1])) g_string_truncate(url, url->len - 1);
            guint opens = 0, closes = 0;
            for (gsize i = 0; i < url->len; ++i) { opens += url->str[i] == '('; closes += url->str[i] == ')'; }
            while (url->len && closes > opens && url->str[url->len - 1] == ')') { g_string_truncate(url, url->len - 1); --closes; }
            s->candidate_bytes += url->len;
            if (s->candidate_bytes > MAX_CANDIDATES) s->status = FAILED;
            else json_builder_add_string_value(s->json, url->str);
            g_string_free(url, TRUE);
        }
        g_free(raw);
        if (s->status != OK || !g_match_info_next(match, NULL)) break;
    }
    g_match_info_free(match);
}

static gboolean instance(ICalComponent *comp, ICalTime *start, ICalTime *end,
                         gpointer data, GCancellable *cancel, GError **error) {
    (void)cancel; (void)error;
    Scan *s = data;
    if (s->status != OK) return FALSE;
    if (i_cal_component_get_status(comp) == I_CAL_STATUS_CANCELLED) return TRUE;
    if (!start || !end) { s->status = FAILED; return FALSE; }
    gboolean all_day = i_cal_time_is_date(start);
    g_autoptr(GDateTime) a = local_time(start, all_day);
    g_autoptr(GDateTime) b = local_time(end, all_day);
    if (!a || !b || g_date_time_compare(b, a) < 0) { s->status = FAILED; return FALSE; }
    if (g_date_time_compare(a, s->end) >= 0 ||
        (g_date_time_compare(a, s->today) < 0 && g_date_time_compare(b, s->today) <= 0)) return TRUE;
    if (++s->count > MAX_EVENTS) { s->status = TOO_MANY; return FALSE; }
    GDateTime *visible = g_date_time_compare(a, s->today) < 0 ? s->today : a;
    g_autofree gchar *key = g_date_time_format(visible, "%Y-%m-%d");
    if (s->month_only) {
        GDateTime *clipped = g_date_time_compare(b, s->end) > 0 ? s->end : b;
        g_autoptr(GDateTime) midnight = g_date_time_new_local(g_date_time_get_year(clipped),
            g_date_time_get_month(clipped), g_date_time_get_day_of_month(clipped), 0, 0, 0);
        if (!midnight || !*s->calendar_id || strlen(s->calendar_id) > 4096) { s->status = FAILED; return FALSE; }
        g_autoptr(GDateTime) previous = NULL;
        if (g_date_time_compare(clipped, visible) > 0 && g_date_time_equal(clipped, midnight)) {
            previous = g_date_time_add_seconds(clipped, -1);
            if (!previous) { s->status = FAILED; return FALSE; }
            clipped = previous;
        }
        g_autofree gchar *last = g_date_time_format(clipped, "%Y-%m-%d");
        const gchar *title = i_cal_component_get_summary(comp);
        if (title && strlen(title) > 4096) { s->status = FAILED; return FALSE; }
        g_autofree gchar *ad = g_date_time_format(a, "%Y-%m-%d");
        g_autofree gchar *bd = g_date_time_format(b, "%Y-%m-%d");
        g_autofree gchar *at = g_date_time_format(a, "%H:%M");
        g_autofree gchar *bt = g_date_time_format(b, "%H:%M");
        g_autofree gchar *time_label = all_day ? g_strdup("All day") :
            (strcmp(ad, bd) ? g_strdup("Multi-day") : g_strconcat(at, " – ", bt, NULL));
        s->metadata_bytes += strlen(s->calendar_id) + (title ? strlen(title) : 0) + 256;
        if (!key || !last || s->metadata_bytes > MAX_JSON) { s->status = FAILED; return FALSE; }
        JsonBuilder *j = s->json;
        json_builder_begin_object(j);
        string_field(j, "first", key); string_field(j, "last", last);
        string_field(j, "title", title); string_field(j, "time", time_label);
        json_builder_set_member_name(j, "order"); json_builder_add_int_value(j, all_day ? G_MININT64 : g_date_time_to_unix(a));
        string_field(j, "calendar_id", s->calendar_id);
        json_builder_set_member_name(j, "calendar_color");
        if (s->calendar_color && strlen(s->calendar_color) == 7) json_builder_add_string_value(j, s->calendar_color);
        else json_builder_add_null_value(j);
        json_builder_set_member_name(j, "all_day"); json_builder_add_boolean_value(j, all_day);
        json_builder_set_member_name(j, "past"); json_builder_add_boolean_value(j, g_date_time_compare(b, s->now) <= 0);
        json_builder_end_object(j);
        return TRUE;
    }
    g_autoptr(GDateTime) next = s->day_only ? g_date_time_add_days(s->now, 1) : NULL;
    g_autofree gchar *today = g_date_time_format(s->day_only ? s->now : s->today, "%Y-%m-%d");
    g_autofree gchar *tomorrow = g_date_time_format(next ? next : s->tomorrow, "%Y-%m-%d");
    g_autofree gchar *date = g_date_time_format(visible, "%a, %d %b");
    g_autofree gchar *day = g_strconcat(!strcmp(key, today) ? "Today · " : !strcmp(key, tomorrow) ? "Tomorrow · " : "", date, NULL);
    g_autofree gchar *ad = g_date_time_format(a, "%Y-%m-%d");
    g_autofree gchar *bd = g_date_time_format(b, "%Y-%m-%d");
    const gchar *fmt = !strcmp(ad, bd) ? "%H:%M" : "%Y-%m-%d %H:%M";
    g_autofree gchar *at = g_date_time_format(a, fmt);
    g_autofree gchar *bt = g_date_time_format(b, fmt);
    g_autofree gchar *time_label = all_day ? g_strdup("All day") : g_strconcat(at, " – ", bt, NULL);
    const gchar *title = i_cal_component_get_summary(comp);
    if ((title && strlen(title) > 4096) || strlen(s->calendar) > 4096 || strlen(s->calendar_id) > 4096) { s->status = FAILED; return FALSE; }
    s->metadata_bytes += (title ? strlen(title) : 0) + strlen(s->calendar) + strlen(s->calendar_id) + 256;
    if (s->metadata_bytes > MAX_JSON) { s->status = FAILED; return FALSE; }
    JsonBuilder *j = s->json;
    json_builder_begin_object(j);
    string_field(j, "day_key", key); string_field(j, "day_label", day);
    json_builder_set_member_name(j, "order"); json_builder_add_int_value(j, all_day ? G_MININT64 : g_date_time_to_unix(a));
    string_field(j, "title", title); string_field(j, "calendar", s->calendar);
    string_field(j, "calendar_id", s->calendar_id); string_field(j, "time", time_label);
    json_builder_set_member_name(j, "calendar_color");
    if (s->calendar_color && strlen(s->calendar_color) == 7) json_builder_add_string_value(j, s->calendar_color);
    else json_builder_add_null_value(j);
    string_field(j, "status", g_date_time_compare(b, s->now) <= 0 ? "past" : g_date_time_compare(a, s->now) > 0 ? "upcoming" : "current");
    json_builder_set_member_name(j, "attendees");
    gint attendees = i_cal_component_count_properties(comp, I_CAL_ATTENDEE_PROPERTY);
    if (attendees > 0) json_builder_add_int_value(j, attendees); else json_builder_add_null_value(j);
    json_builder_set_member_name(j, "recurring");
    json_builder_add_boolean_value(j, i_cal_component_count_properties(comp, I_CAL_RRULE_PROPERTY) > 0 ||
        i_cal_component_count_properties(comp, I_CAL_RDATE_PROPERTY) > 0 || i_cal_component_count_properties(comp, I_CAL_RECURRENCEID_PROPERTY) > 0);
    json_builder_set_member_name(j, "meeting_candidates"); json_builder_begin_array(j);
    ICalProperty *url = i_cal_component_get_first_property(comp, I_CAL_URL_PROPERTY);
    if (url) {
        const gchar *direct = i_cal_property_get_url(url);
        if (direct && strlen(direct) <= 8192) {
            s->candidate_bytes += strlen(direct);
            if (s->candidate_bytes > MAX_CANDIDATES) s->status = FAILED;
            else json_builder_add_string_value(j, direct);
        }
        g_object_unref(url);
    }
    candidates(s, i_cal_component_get_location(comp));
    candidates(s, i_cal_component_get_description(comp));
    json_builder_end_array(j); json_builder_end_object(j);
    return s->status == OK;
}

/* Shared catalogue encoder; the settings query does not connect calendar clients. */
static gboolean calendar_catalogue(JsonBuilder *json, ESourceRegistry *registry, GList *sources) {
    if (g_list_length(sources) > 4096) return FALSE;
    json_builder_begin_array(json);
    for (GList *p = sources; p; p = p->next) {
        ESource *source = p->data;
        const gchar *id = e_source_get_uid(source), *name = e_source_get_display_name(source);
        if (!id || !name || strlen(id) > 4096 || strlen(name) > 4096) return FALSE;
        json_builder_begin_object(json);
        string_field(json, "id", id); string_field(json, "name", name);
        /* The parent source is often the account or collection. It is an
         * optional display label, not a calendar identifier or credential. */
        const gchar *parent_id = e_source_get_parent(source);
        if (parent_id && *parent_id) {
            ESource *parent = e_source_registry_ref_source(registry, parent_id);
            if (parent) {
                const gchar *title = e_source_get_display_name(parent);
                if (title && strlen(title) <= 4096) string_field(json, "source", title);
                g_object_unref(parent);
            }
        }
        json_builder_end_object(json);
    }
    json_builder_end_array(json);
    return TRUE;
}

static gchar *encode_json(JsonBuilder *json) {
    JsonNode *root = json_builder_get_root(json);
    JsonGenerator *generator = json_generator_new();
    json_generator_set_root(generator, root);
    gsize length = 0;
    gchar *result = json_generator_to_data(generator, &length);
    if (!result || length > MAX_JSON) g_clear_pointer(&result, g_free);
    json_node_free(root); g_object_unref(generator);
    return result;
}

char *agenda_eds_list(int *status) {
    *status = FAILED;
    g_autoptr(GError) error = NULL;
    ESourceRegistry *registry = e_source_registry_new_sync(NULL, &error);
    if (!registry) { *status = NO_SERVICE; return NULL; }
    GList *sources = e_source_registry_list_enabled(registry, E_SOURCE_EXTENSION_CALENDAR);
    JsonBuilder *json = json_builder_new();
    gchar *result = calendar_catalogue(json, registry, sources) ? encode_json(json) : NULL;
    if (result) *status = OK;
    g_object_unref(json); g_list_free_full(sources, g_object_unref); g_object_unref(registry);
    return result;
}

/* Only invoked for a foreground snapshot. EDS owns account configuration. */
static char *read_range(int *status, int days, int year, int month, int day) {
    *status = FAILED;
    gboolean monthly = year != 0 && day == 0;
    if (year != 0 && (year < 1 || year > 9999 || month < 1 || month > 12 || day < 0 || day > 31)) return NULL;
    if (monthly ? (year == 9999 && month == 12) : (days < 1 || days > 30)) return NULL;
    g_autoptr(GError) error = NULL;
    ESourceRegistry *registry = e_source_registry_new_sync(NULL, &error);
    if (!registry) { *status = NO_SERVICE; return NULL; }
    GList *sources = e_source_registry_list_enabled(registry, E_SOURCE_EXTENSION_CALENDAR);
    if (!sources) { g_object_unref(registry); *status = NO_CALENDARS; return NULL; }
    Scan s = {0};
    s.json = json_builder_new();
    s.links = g_regex_new("(?<![A-Za-z0-9+.-])https://[^\\s<>\"']+", G_REGEX_CASELESS, 0, NULL);
    s.now = g_date_time_new_now_local();
    s.month_only = monthly;
    s.day_only = year != 0 && !monthly;
    s.today = year != 0 ? g_date_time_new_local(year, month, monthly ? 1 : day, 0, 0, 0) :
        g_date_time_new_local(g_date_time_get_year(s.now), g_date_time_get_month(s.now), g_date_time_get_day_of_month(s.now), 0, 0, 0);
    s.tomorrow = s.today ? g_date_time_add_days(s.today, 1) : NULL;
    s.end = s.today ? (monthly ? g_date_time_new_local(month == 12 ? year + 1 : year, month == 12 ? 1 : month + 1, 1, 0, 0, 0) : g_date_time_add_days(s.today, days)) : NULL;
    if (s.day_only && s.end) {
        GDateTime *boundary = g_date_time_new_local(g_date_time_get_year(s.end), g_date_time_get_month(s.end),
            g_date_time_get_day_of_month(s.end), 0, 0, 0);
        g_date_time_unref(s.end);
        s.end = boundary;
    }
    s.status = s.links && s.today && s.tomorrow && s.end ? OK : FAILED;
    if (s.day_only && s.today && (g_date_time_get_year(s.today) != year || g_date_time_get_month(s.today) != month || g_date_time_get_day_of_month(s.today) != day)) s.status = FAILED;
    gchar *result = NULL;
    if (s.status != OK) goto cleanup;
    json_builder_begin_object(s.json);
    json_builder_set_member_name(s.json, "calendars");
    if (!calendar_catalogue(s.json, registry, sources)) { s.status = FAILED; goto cleanup; }
    json_builder_set_member_name(s.json, monthly ? "spans" : "events");
    json_builder_begin_array(s.json);
    for (GList *p = sources; p && s.status == OK; p = p->next) {
        ESource *source = p->data;
        s.calendar = e_source_get_display_name(source); s.calendar_id = e_source_get_uid(source);
        if (!s.calendar || !s.calendar_id) { s.status = FAILED; break; }
        g_autofree gchar *color = e_source_selectable_dup_color(E_SOURCE_SELECTABLE(e_source_get_extension(source, E_SOURCE_EXTENSION_CALENDAR)));
        s.calendar_color = color;
        EClient *client = e_cal_client_connect_sync(source, E_CAL_CLIENT_SOURCE_TYPE_EVENTS, (guint32)-1, NULL, &error);
        if (!client) { s.status = FAILED; break; }
        /* Match local timezone for floating times where libical knows the zone. */
        ICalTimezone *zone = e_cal_util_get_system_timezone();
        if (zone) e_cal_client_set_default_timezone(E_CAL_CLIENT(client), zone);
        /* EDS expands recurring instances including detached exceptions. Its
         * synchronous generation API returns void; preflight the bounded query
         * to detect backend read errors before generating instances. */
        g_autoptr(GDateTime) utc_from = g_date_time_to_utc(s.today);
        g_autoptr(GDateTime) utc_to = g_date_time_to_utc(s.end);
        g_autofree gchar *a = g_date_time_format(utc_from, "%Y%m%dT%H%M%SZ");
        g_autofree gchar *b = g_date_time_format(utc_to, "%Y%m%dT%H%M%SZ");
        g_autofree gchar *expr = g_strdup_printf("(occur-in-time-range? (make-time \"%s\") (make-time \"%s\"))", a, b);
        GSList *objects = NULL;
        if (!e_cal_client_get_object_list_sync(E_CAL_CLIENT(client), expr, &objects, NULL, &error)) s.status = FAILED;
        else if (g_slist_length(objects) > MAX_EVENTS) s.status = TOO_MANY;
        g_slist_free_full(objects, g_object_unref);
        if (s.status == OK) e_cal_client_generate_instances_sync(E_CAL_CLIENT(client),
            (time_t)g_date_time_to_unix(s.today), (time_t)g_date_time_to_unix(s.end), NULL, instance, &s);
        g_object_unref(client);
    }
    json_builder_end_array(s.json);
    json_builder_end_object(s.json);
    if (s.status == OK) {
        result = encode_json(s.json);
        if (!result) s.status = FAILED;
    }
cleanup:
    *status = s.status;
    if (s.links) g_regex_unref(s.links);
    g_date_time_unref(s.now); g_clear_pointer(&s.today, g_date_time_unref); g_clear_pointer(&s.tomorrow, g_date_time_unref); g_clear_pointer(&s.end, g_date_time_unref);
    g_object_unref(s.json); g_list_free_full(sources, g_object_unref); g_object_unref(registry);
    return result;
}

char *agenda_eds_read(int *status, int days) { return read_range(status, days, 0, 0, 0); }

char *agenda_eds_month(int *status, int year, int month) {
    if (year < 1) { *status = FAILED; return NULL; }
    return read_range(status, 0, year, month, 0);
}

char *agenda_eds_day(int *status, int year, int month, int day) {
    if (year < 1 || day < 1) { *status = FAILED; return NULL; }
    return read_range(status, 1, year, month, day);
}

void agenda_eds_free(char *data) { g_free(data); }
