/* Synthetic event serialization; no registry, D-Bus or personal calendars. */
#include "eds.c"

int main(void) {
    Scan s = {0};
    s.json = json_builder_new();
    s.links = g_regex_new("(?<![A-Za-z0-9+.-])https://[^\\s<>\"']+", G_REGEX_CASELESS, 0, NULL);
    s.today = g_date_time_new_local(2026, 12, 10, 0, 0, 0);
    s.tomorrow = g_date_time_add_days(s.today, 1);
    s.end = g_date_time_add_days(s.today, 7);
    s.now = g_date_time_add_hours(s.today, 8);
    s.calendar = "Synthetic"; s.calendar_id = "test-id"; s.calendar_color = "#ff8000";
    ICalComponent *comp = i_cal_component_new_from_string(
        "BEGIN:VEVENT\r\nUID:test\r\nDTSTART:20261210T090000Z\r\nDTEND:20261210T100000Z\r\n"
        "SUMMARY:Test\r\nRRULE:FREQ=DAILY;COUNT=2\r\nATTENDEE:mailto:example@example.invalid\r\n"
        "DESCRIPTION:Join (https://meet.google.com/abc-defg-hij)\r\nEND:VEVENT\r\n");
    ICalComponent *all_day = i_cal_component_new_from_string(
        "BEGIN:VEVENT\r\nUID:all\r\nDTSTART;VALUE=DATE:20261211\r\nDTEND;VALUE=DATE:20261212\r\nSUMMARY:Day\r\nEND:VEVENT\r\n");
    ICalComponent *cancelled = i_cal_component_new_from_string(
        "BEGIN:VEVENT\r\nUID:cancel\r\nDTSTART:20261210T090000Z\r\nDTEND:20261210T100000Z\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\n");
    g_assert_nonnull(comp); g_assert_nonnull(all_day); g_assert_nonnull(cancelled);
    json_builder_begin_array(s.json);
    ICalComponent *components[] = {comp, all_day, cancelled};
    for (guint i = 0; i < G_N_ELEMENTS(components); ++i) {
        ICalTime *start = i_cal_component_get_dtstart(components[i]);
        ICalTime *end = i_cal_component_get_dtend(components[i]);
        g_assert_true(instance(components[i], start, end, &s, NULL, NULL));
        g_object_unref(start); g_object_unref(end); g_object_unref(components[i]);
    }
    json_builder_end_array(s.json);
    g_assert_cmpint(s.count, ==, 2);
    JsonNode *root = json_builder_get_root(s.json);
    JsonArray *rows = json_node_get_array(root);
    JsonObject *first = json_array_get_object_element(rows, 0);
    JsonObject *second = json_array_get_object_element(rows, 1);
    g_assert_cmpstr(json_object_get_string_member(first, "time"), ==, "11:00 – 12:00");
    g_assert_cmpstr(json_object_get_string_member(first, "calendar_color"), ==, "#ff8000");
    g_assert_true(json_object_get_boolean_member(first, "recurring"));
    g_assert_cmpuint(json_node_get_value_type(json_object_get_member(first, "recurring")), ==, G_TYPE_BOOLEAN);
    g_assert_cmpint(json_object_get_int_member(first, "attendees"), ==, 1);
    g_assert_cmpstr(json_array_get_string_element(json_object_get_array_member(first, "meeting_candidates"), 0), ==, "https://meet.google.com/abc-defg-hij");
    g_assert_cmpstr(json_object_get_string_member(second, "day_key"), ==, "2026-12-11");
    g_assert_cmpstr(json_object_get_string_member(second, "time"), ==, "All day");
    g_assert_false(json_object_get_boolean_member(second, "recurring"));
    json_node_free(root); g_object_unref(s.json);
    // Monthly read: clipped multi-day span and exclusive midnight end.
    s.json = json_builder_new(); s.month_only = TRUE; s.count = 0;
    ICalComponent *span = i_cal_component_new_from_string(
        "BEGIN:VEVENT\r\nUID:span\r\nDTSTART;VALUE=DATE:20261209\r\nDTEND;VALUE=DATE:20261212\r\n"
        "SUMMARY:Private title\r\nDESCRIPTION:Private notes\r\nEND:VEVENT\r\n");
    ICalTime *start = i_cal_component_get_dtstart(span);
    ICalTime *end = i_cal_component_get_dtend(span);
    json_builder_begin_array(s.json);
    g_assert_true(instance(span, start, end, &s, NULL, NULL));
    json_builder_end_array(s.json);
    root = json_builder_get_root(s.json);
    JsonObject *month = json_array_get_object_element(json_node_get_array(root), 0);
    g_assert_cmpstr(json_object_get_string_member(month, "first"), ==, "2026-12-10");
    g_assert_cmpstr(json_object_get_string_member(month, "last"), ==, "2026-12-11");
    g_assert_true(json_object_get_boolean_member(month, "all_day"));
    g_assert_cmpstr(json_object_get_string_member(month, "title"), ==, "Private title");
    g_assert_cmpstr(json_object_get_string_member(month, "time"), ==, "All day");
    g_assert_false(json_object_has_member(month, "meeting_candidates"));
    g_assert_false(json_object_has_member(month, "attendees"));
    g_assert_false(json_object_has_member(month, "notes"));
    json_node_free(root); g_object_unref(s.json);
    // Open a particular day (not today): an overlapping all-day event is
    // returned under the selected date, and the relative label is real.
    s.json = json_builder_new(); s.month_only = FALSE; s.day_only = TRUE; s.count = 0;
    g_date_time_unref(s.today); g_date_time_unref(s.tomorrow); g_date_time_unref(s.end);
    s.today = g_date_time_new_local(2026, 12, 11, 0, 0, 0);
    s.tomorrow = g_date_time_add_days(s.today, 1);
    s.end = g_date_time_add_days(s.today, 1);
    json_builder_begin_array(s.json);
    g_assert_true(instance(span, start, end, &s, NULL, NULL));
    json_builder_end_array(s.json);
    root = json_builder_get_root(s.json);
    JsonObject *selected_day = json_array_get_object_element(json_node_get_array(root), 0);
    g_assert_cmpstr(json_object_get_string_member(selected_day, "day_key"), ==, "2026-12-11");
    g_assert_true(g_str_has_prefix(json_object_get_string_member(selected_day, "day_label"), "Tomorrow · "));
    g_assert_cmpstr(json_object_get_string_member(selected_day, "time"), ==, "All day");
    g_object_unref(start); g_object_unref(end); g_object_unref(span);
    json_node_free(root); g_object_unref(s.json); g_regex_unref(s.links);
    g_date_time_unref(s.today); g_date_time_unref(s.tomorrow); g_date_time_unref(s.end); g_date_time_unref(s.now);
    g_print("Agenda EDS synthetic normalization passed\n");
    return 0;
}
