#include <gio/gio.h>
#include <json-glib/json-glib.h>
#include <gtk/gtk.h>
#include <libayatana-appindicator/app-indicator.h>
#include <webkit2/webkit2.h>
#include <glib-unix.h>
#include <sqlite3.h>
#include <fftw3.h>
#include <math.h>

#define FOX_ID "io.foxmusic.FoxMusic"
#define WINDOW_BUS FOX_ID ".Window"
#define WINDOW_PATH "/io/foxmusic/FoxMusic/Window"
#define BUS "org.mpris.MediaPlayer2.spotify"
#define ROOT "org.mpris.MediaPlayer2"
#define PLAYER ROOT ".Player"
#define PATH "/org/mpris/MediaPlayer2"
#define PROPS "org.freedesktop.DBus.Properties"
extern void fox_dispatch(const char *);
static GDBusConnection *bus;
static GDBusNodeInfo *info;
static GVariant *root_caps;
static gint64 refresh_root;
static void change(GDBusConnection *c, const char *s, const char *p, const char *i, const char *m,
                   GVariant *v, gpointer data) {
    fox_dispatch(data);
}
int connect_bus(void) {
    if (bus && !g_dbus_connection_is_closed(bus))
        return 1;
    g_clear_pointer(&root_caps, g_variant_unref);
    g_clear_pointer(&info, g_dbus_node_info_unref);
    g_clear_object(&bus);
    bus = g_bus_get_sync(G_BUS_TYPE_SESSION, NULL, NULL);
    if (!bus)
        return 0;
    g_dbus_connection_set_exit_on_close(bus, FALSE);
    g_dbus_connection_signal_subscribe(bus, BUS, PROPS, "PropertiesChanged", PATH, NULL, 0, change,
                                       "refresh", NULL);
    g_dbus_connection_signal_subscribe(bus, BUS, PLAYER, "Seeked", PATH, NULL, 0, change, "seeked",
                                       NULL);
    g_dbus_connection_signal_subscribe(bus, "org.freedesktop.DBus", "org.freedesktop.DBus",
                                       "NameOwnerChanged", "/org/freedesktop/DBus", BUS, 0, change,
                                       "owner", NULL);
    return 1;
}
static GVariant *call(const char *iface, const char *method, GVariant *args, GError **err) {
    return g_dbus_connection_call_sync(bus, BUS, PATH, iface, method, args, NULL,
                                       G_DBUS_CALL_FLAGS_NO_AUTO_START, 2200, NULL, err);
}
static gboolean method(GDBusInterfaceInfo *i, const char *n) {
    return i && g_dbus_interface_info_lookup_method(i, n);
}
static gboolean writable(GDBusInterfaceInfo *i, const char *n) {
    GDBusPropertyInfo *p = i ? g_dbus_interface_info_lookup_property(i, n) : NULL;
    return p && (p->flags & G_DBUS_PROPERTY_INFO_FLAGS_WRITABLE);
}
static gchar *serialize(GVariant *dict) {
    g_autoptr(JsonNode) node = json_gvariant_serialize(dict);
    return json_to_string(node, FALSE);
}
void forget_interface(void) {
    g_clear_pointer(&info, g_dbus_node_info_unref);
    g_clear_pointer(&root_caps, g_variant_unref);
}
char *snapshot(void) {
    if (!connect_bus())
        return g_strdup("{\"status\":\"bus\"}");
    g_autoptr(GError) err = NULL;
    g_autoptr(GVariant) result = call(PROPS, "GetAll", g_variant_new("(s)", PLAYER), &err);
    if (!result) {
        gboolean absent = g_error_matches(err, G_DBUS_ERROR, G_DBUS_ERROR_SERVICE_UNKNOWN) ||
                          g_error_matches(err, G_DBUS_ERROR, G_DBUS_ERROR_NAME_HAS_NO_OWNER);
        forget_interface();
        return g_strdup(absent ? "{\"status\":\"absent\"}" : "{\"status\":\"waiting\"}");
    }
    if (!info) {
        g_autoptr(GVariant) xml =
            call("org.freedesktop.DBus.Introspectable", "Introspect", NULL, NULL);
        if (xml) {
            const char *s;
            g_variant_get(xml, "(&s)", &s);
            info = g_dbus_node_info_new_for_xml(s, NULL);
        }
    }
    GDBusInterfaceInfo *i = info ? g_dbus_node_info_lookup_interface(info, PLAYER) : NULL;
    GDBusInterfaceInfo *r = info ? g_dbus_node_info_lookup_interface(info, ROOT) : NULL;
    g_autoptr(GVariant) dict = g_variant_get_child_value(result, 0);
    GVariantDict d;
    g_variant_dict_init(&d, dict);
    g_variant_dict_insert(&d, "status", "s", "online");
    const char *methods[] = {"PlayPause",   "Play", "Pause", "Stop", "Next", "Previous",
                             "SetPosition", "Seek", "OpenUri", NULL};
    for (int k = 0; methods[k]; ++k)
        g_variant_dict_insert(&d, methods[k], "b", method(i, methods[k]));
    const char *props[] = {"Shuffle", "LoopStatus", "Volume", NULL};
    for (int k = 0; props[k]; ++k)
        if (!writable(i, props[k]))
            g_variant_dict_remove(&d, props[k]);
    if (!g_variant_dict_contains(&d, "Position")) {
        g_autoptr(GVariant) pos =
            call(PROPS, "Get", g_variant_new("(ss)", PLAYER, "Position"), NULL);
        if (pos) {
            g_autoptr(GVariant) p = NULL;
            g_variant_get(pos, "(v)", &p);
            g_variant_dict_insert_value(&d, "Position", p);
        }
    }
    if (!root_caps || g_get_monotonic_time() >= refresh_root) {
        g_clear_pointer(&root_caps, g_variant_unref);
        g_autoptr(GVariant) caps = call(PROPS, "GetAll", g_variant_new("(s)", ROOT), NULL);
        if (caps)
            root_caps = g_variant_get_child_value(caps, 0);
        refresh_root = g_get_monotonic_time() + 30 * G_TIME_SPAN_SECOND;
    }
    for (int k = 0; k < 2; k++) {
        const char *n = k ? "Quit" : "Raise";
        g_autofree char *key = g_strconcat("Can", n, NULL);
        gboolean value = FALSE;
        if (root_caps && method(r, n))
            g_variant_lookup(root_caps, key, "b", &value);
        g_variant_dict_insert(&d, n, "b", value);
    }
    g_autoptr(GVariant) full = g_variant_ref_sink(g_variant_dict_end(&d));
    return serialize(full);
}
char *control(const char *action, const char *text, double value) {
    if (!connect_bus())
        return g_strdup("Нет соединения с D-Bus");
    GVariant *args = NULL, *prop = NULL;
    const char *iface = PLAYER;
    if (!strcmp(action, "Volume"))
        prop = g_variant_new_double(CLAMP(value, 0, 1));
    if (!strcmp(action, "Shuffle"))
        prop = g_variant_new_boolean(value != 0);
    if (!strcmp(action, "LoopStatus"))
        prop = g_variant_new_string(text);
    if (!strcmp(action, "OpenUri"))
        args = g_variant_new("(s)", text);
    if (!strcmp(action, "Seek"))
        args = g_variant_new("(x)", (gint64)value);
    if (!strcmp(action, "SetPosition")) {
        if (!g_variant_is_object_path(text))
            return g_strdup("Нет идентификатора для перемотки");
        args = g_variant_new("(ox)", text, (gint64)value);
    }
    if (!strcmp(action, "Quit") || !strcmp(action, "Raise"))
        iface = ROOT;
    if (prop) {
        args = g_variant_new("(ssv)", PLAYER, action, prop);
        iface = PROPS;
        action = "Set";
    }
    g_autoptr(GError) err = NULL;
    g_autoptr(GVariant) result = call(iface, action, args, &err);
    return result ? NULL : g_strdup(err->message);
}
char *sample_dict(void) {
    g_autoptr(GVariant) v = g_variant_parse(NULL,
                                            "{'Metadata': <{'mpris:length': <int64 125000000>, "
                                            "'xesam:artist': <['A','B']>}>, 'CanPlay': <true>}",
                                            NULL, NULL, NULL);
    return serialize(v);
}
static GtkWindow *window;
#include "tray.h"
#include "pin.h"
#include "mini.h"
// Secondary launches request the existing window, including when hidden in the tray.
void present_existing(void) {
    g_autoptr(GDBusConnection) conn = g_bus_get_sync(G_BUS_TYPE_SESSION, NULL, NULL);
    if (!conn)
        return;
    g_dbus_connection_emit_signal(conn, WINDOW_BUS, WINDOW_PATH, WINDOW_BUS, "Present", NULL, NULL);
    g_dbus_connection_flush_sync(conn, NULL, NULL);
}
static void set_window_identity(GtkWidget *widget, gpointer data) {
    GdkWindow *surface = gtk_widget_get_window(widget);
    if (surface && GDK_IS_WAYLAND_WINDOW(surface))
        gdk_wayland_window_set_application_id(surface, FOX_ID);
}
static void (*evaluate)(const char *);
static void (*finish)(void);
static gboolean deliver(gpointer data) {
    const char *script = data;
    if (!strcmp(script, "exit"))
        finish();
    else if (g_str_has_prefix(script, "menu:"))
        tray_state(script + 5);
    else if (!strcmp(script, "hide"))
        gtk_widget_hide(GTK_WIDGET(window));
    else if (!strcmp(script, "show"))
        gtk_window_present(window);
    else if (!strcmp(script, "full"))
        gtk_window_fullscreen(window);
    else if (!strcmp(script, "normal"))
        gtk_window_unfullscreen(window);
    else if (!strcmp(script, "mini"))
        set_mini(TRUE);
    else if (!strcmp(script, "large"))
        set_mini(FALSE);
    else if (!strcmp(script, "mini-drag"))
        move_mini();
    else if (!strcmp(script, "pin"))
        x11_pin(TRUE);
    else if (!strcmp(script, "unpin"))
        x11_pin(FALSE);
    else
        evaluate(script);
    return G_SOURCE_REMOVE;
}
void post(const char *script) {
    g_idle_add_full(G_PRIORITY_DEFAULT_IDLE, deliver, g_strdup(script), g_free);
}
#ifdef STANDALONE
static gboolean close_window(GtkWidget *w, GdkEvent *e, gpointer data) {
    fox_dispatch("close");
    return TRUE;
}
#endif
static gboolean request_exit(gpointer unused) {
    fox_dispatch("exit");
    return G_SOURCE_CONTINUE;
}
void setup_window(GtkWindow *w, void (*eval)(const char *), void (*quit)(void), const char *icon) {
    window = w;
    setup_mini(w);
    g_atomic_int_set(&wayland, GDK_IS_WAYLAND_DISPLAY(gtk_widget_get_display(GTK_WIDGET(w))));
    evaluate = eval;
    finish = quit;
    gtk_window_set_icon_from_file(w, icon, NULL);
    g_signal_connect(w, "realize", G_CALLBACK(set_window_identity), NULL);
    if (gtk_widget_get_realized(GTK_WIDGET(w)))
        set_window_identity(GTK_WIDGET(w), NULL);
    g_autoptr(GDBusConnection) conn = g_bus_get_sync(G_BUS_TYPE_SESSION, NULL, NULL);
    if (conn) {
        g_dbus_connection_signal_subscribe(conn, NULL, WINDOW_BUS, "Present", WINDOW_PATH, NULL, 0,
                                           change, "show", NULL);
        g_bus_own_name_on_connection(conn, WINDOW_BUS, G_BUS_NAME_OWNER_FLAGS_NONE, NULL, NULL,
                                     NULL, NULL);
    }
    setup_tray(icon);
    g_unix_signal_add(SIGTERM, request_exit, NULL);
    g_unix_signal_add(SIGINT, request_exit, NULL);
}
#ifdef STANDALONE
static WebKitWebView *view;
static void js(const char *script) {
    webkit_web_view_evaluate_javascript(view, script, -1, NULL, NULL, NULL, NULL, NULL);
}
static void message(WebKitUserContentManager *m, WebKitJavascriptResult *result, gpointer data) {
    g_autofree char *s = jsc_value_to_string(webkit_javascript_result_get_js_value(result));
    fox_dispatch(s);
}
static gboolean policy(WebKitWebView *v, WebKitPolicyDecision *d, WebKitPolicyDecisionType type,
                       gpointer data) {
    if (type == WEBKIT_POLICY_DECISION_TYPE_RESPONSE)
        return FALSE;
    WebKitNavigationAction *a = webkit_navigation_policy_decision_get_navigation_action(
        WEBKIT_NAVIGATION_POLICY_DECISION(d));
    const char *uri = webkit_uri_request_get_uri(webkit_navigation_action_get_request(a));
    if (g_strcmp0(uri, "about:blank") == 0)
        return FALSE;
    webkit_policy_decision_ignore(d);
    return TRUE;
}
void gui(const char *html, const char *icon) {
    g_set_prgname(FOX_ID);
    g_set_application_name("FoxMusic");
    if (!gtk_init_check(NULL, NULL)) {
        g_printerr("FoxMusic: нет доступа к дисплею Wayland или X11\n");
        exit(1);
    }
    gdk_set_program_class(FOX_ID);
    GtkWidget *w = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_title(GTK_WINDOW(w), "FoxMusic");
    gtk_window_set_default_size(GTK_WINDOW(w), 1180, 780);
    gtk_widget_set_size_request(w, 360, 136);
    setup_window(GTK_WINDOW(w), js, gtk_main_quit, icon);
    g_signal_connect(w, "delete-event", G_CALLBACK(close_window), NULL);
    view = WEBKIT_WEB_VIEW(webkit_web_view_new());
    WebKitUserContentManager *m = webkit_web_view_get_user_content_manager(view);
    g_signal_connect(m, "script-message-received::fox", G_CALLBACK(message), NULL);
    webkit_user_content_manager_register_script_message_handler(m, "fox");
    g_signal_connect(view, "decide-policy", G_CALLBACK(policy), NULL);
    GdkRGBA bg = {0.06, 0.06, 0.07, 1};
    webkit_web_view_set_background_color(view, &bg);
    gtk_container_add(GTK_CONTAINER(w), GTK_WIDGET(view));
    webkit_web_view_load_html(view, html, NULL);
    gtk_widget_show_all(w);
    gtk_main();
}
#endif
sqlite3 *db_open(const char *path) {
    sqlite3 *db = NULL;
    if (sqlite3_open(path, &db) != SQLITE_OK) {
        sqlite3_close(db);
        return NULL;
    }
    sqlite3_busy_timeout(db, 2000);
    return db;
}
// Statements returning data use a single JSON column. All values are bound separately.
char *query_db(sqlite3 *db, const char *sql, const char **values, int n) {
    sqlite3_stmt *st = NULL;
    if (sqlite3_prepare_v2(db, sql, -1, &st, NULL) != SQLITE_OK)
        return g_strdup(sqlite3_errmsg(db));
    for (int i = 0; i < n; ++i)
        sqlite3_bind_text(st, i + 1, values[i], -1, SQLITE_STATIC);
    GString *out = g_string_new("[");
    int rc;
    while ((rc = sqlite3_step(st)) == SQLITE_ROW) {
        if (out->len > 1)
            g_string_append_c(out, ',');
        const char *row = (const char *)sqlite3_column_text(st, 0);
        g_string_append(out, row ? row : "null");
    }
    sqlite3_finalize(st);
    if (rc != SQLITE_DONE) {
        g_string_free(out, TRUE);
        return g_strdup(sqlite3_errmsg(db));
    }
    g_string_append_c(out, ']');
    return g_string_free(out, FALSE);
}
#include "audio.h"
#include <xcb/xcb.h>
static xcb_atom_t atom(xcb_connection_t *c, const char *name) {
    g_autofree xcb_intern_atom_reply_t *r =
        xcb_intern_atom_reply(c, xcb_intern_atom(c, 0, strlen(name), name), NULL);
    return r ? r->atom : 0;
}
static xcb_get_property_reply_t *prop(xcb_connection_t *c, xcb_window_t w, xcb_atom_t a) {
    return xcb_get_property_reply(
        c, xcb_get_property(c, 0, w, a, XCB_GET_PROPERTY_TYPE_ANY, 0, 4096), NULL);
}
// Ask the WM to iconify only the newly spawned client's X11 window.
void minimize_spotify(uint32_t pid) {
    if (!g_getenv("DISPLAY"))
        return;
    xcb_connection_t *c = xcb_connect(NULL, NULL);
    if (xcb_connection_has_error(c)) {
        xcb_disconnect(c);
        return;
    }
    xcb_window_t root = xcb_setup_roots_iterator(xcb_get_setup(c)).data->root;
    xcb_atom_t list = atom(c, "_NET_CLIENT_LIST"), owner = atom(c, "_NET_WM_PID"),
               change = atom(c, "WM_CHANGE_STATE");
    for (int k = 0; k < 24; k++) {
        g_usleep(400000);
        g_autofree xcb_get_property_reply_t *clients = prop(c, root, list);
        if (!clients || clients->format != 32)
            continue;
        xcb_window_t *windows = xcb_get_property_value(clients);
        for (unsigned i = 0; i < clients->value_len; i++) {
            g_autofree xcb_get_property_reply_t *p = prop(c, windows[i], owner);
            if (!p || p->format != 32 || !p->value_len ||
                *(uint32_t *)xcb_get_property_value(p) != pid)
                continue;
            xcb_client_message_event_t msg = {.response_type = XCB_CLIENT_MESSAGE,
                                              .format = 32,
                                              .window = windows[i],
                                              .type = change,
                                              .data.data32 = {3}};
            xcb_send_event(c, 0, root,
                           XCB_EVENT_MASK_SUBSTRUCTURE_REDIRECT |
                               XCB_EVENT_MASK_SUBSTRUCTURE_NOTIFY,
                           (char *)&msg);
            xcb_flush(c);
            k = 24;
            break;
        }
    }
    xcb_disconnect(c);
}
