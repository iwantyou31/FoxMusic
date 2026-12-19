#include <gdk/gdkwayland.h>
#include <unistd.h>

// xdg-shell gives clients neither global coordinates nor "above". Ask KWin
// about our window and the Spotify process we launch. Calls run outside GTK.
static gint wayland;
#define SCRIPTING "org.kde.kwin.Scripting"
#define PIN_IFACE "io.foxmusic.Pin"
static GVariant *kwin(const char *path, const char *interface, const char *method, GVariant *args) {
    g_autoptr(GError) err = NULL;
    GVariant *reply =
        g_dbus_connection_call_sync(bus, "org.kde.KWin", path, interface, method, args, NULL,
                                    G_DBUS_CALL_FLAGS_NO_AUTO_START, 1700, NULL, &err);
    if (err)
        g_printerr("FoxMusic · KWin %s · %s\n", method, err->message);
    return reply;
}
typedef struct {
    int above;
    double x, y, width, height;
} WindowReply;

static void pin_ack(GDBusConnection *conn, const char *sender, const char *path, const char *iface,
                    const char *method, GVariant *args, GDBusMethodInvocation *inv, gpointer data) {
    WindowReply *reply = data;
    gboolean above;
    const char *x, *y, *width, *height;
    // JS numbers can arrive over D-Bus as either integers or doubles.
    g_variant_get(args, "(b&s&s&s&s)", &above, &x, &y, &width, &height);
    reply->x = g_ascii_strtod(x, NULL);
    reply->y = g_ascii_strtod(y, NULL);
    reply->width = g_ascii_strtod(width, NULL);
    reply->height = g_ascii_strtod(height, NULL);
    reply->above = above ? 1 : 0;
    g_dbus_method_invocation_return_value(inv, NULL);
}
static gboolean pin_timeout(gpointer data) {
    *(int *)data = -1;
    return G_SOURCE_REMOVE;
}
static void unload_script(const char *plugin) {
    g_autoptr(GVariant) unloaded =
        kwin("/Scripting", SCRIPTING, "unloadScript", g_variant_new("(s)", plugin));
}
static gboolean start_script(const char *plugin, const char *source) {
    g_autofree char *file = g_strdup_printf("%s/foxmusic-%s.js", g_get_user_runtime_dir(), plugin);
    if (!g_file_set_contents_full(file, source, -1, G_FILE_SET_CONTENTS_CONSISTENT, 0600, NULL))
        return FALSE;
    g_autoptr(GVariant) loaded =
        kwin("/Scripting", SCRIPTING, "loadScript", g_variant_new("(ss)", file, plugin));
    gint id = -1;
    if (loaded)
        g_variant_get(loaded, "(i)", &id);
    g_autoptr(GVariant) ran = NULL;
    if (id >= 0) {
        g_autofree char *obj = g_strdup_printf("/Scripting/Script%d", id);
        ran = kwin(obj, "org.kde.kwin.Script", "run", NULL);
        if (!ran)
            unload_script(plugin);
    }
    unlink(file);
    return ran != NULL;
}

static int run_window_script(unsigned pid, const char *action, const char *path, GMainContext *context,
                             int *confirmed) {
    g_autofree char *plugin = g_uuid_string_random();
    g_autofree char *source = g_strdup_printf(
        "const own=workspace.windowList().filter(w=>w.pid===%u && w.normalWindow && !w.transient);\n"
        "function confirm(above,x,y,width,height){"
        "callDBus('%s','%s','" PIN_IFACE "','Confirm',above,String(x),String(y),"
        "String(width),String(height));}\n"
        "if(own.length===1){const w=own[0]; %s\n"
        "const g=w.frameGeometry;confirm(w.keepAbove,g.x,g.y,g.width,g.height);}"
        "else confirm(false,0,0,0,0);\n",
        pid, g_dbus_connection_get_unique_name(bus), path, action);
    if (!start_script(plugin, source))
        return -1;
    g_autoptr(GSource) timeout = g_timeout_source_new(900);
    g_source_set_callback(timeout, pin_timeout, confirmed, NULL);
    g_source_attach(timeout, context);
    while (*confirmed == -2)
        g_main_context_iteration(context, TRUE);
    g_source_destroy(timeout);
    unload_script(plugin);
    return *confirmed < 0 ? -1 : *confirmed;
}
static int kwin_process(unsigned pid, const char *action, WindowReply *reply) {
    if (!connect_bus())
        return -1;
    static const GDBusInterfaceVTable vtable = {.method_call = pin_ack};
    g_autoptr(GDBusNodeInfo) api =
        g_dbus_node_info_new_for_xml("<node><interface name='" PIN_IFACE "'><method name='Confirm'>"
                                     "<arg type='b' direction='in'/><arg type='s' direction='in'/>"
                                     "<arg type='s' direction='in'/><arg type='s' direction='in'/>"
                                     "<arg type='s' direction='in'/></method></interface></node>",
                                     NULL);
    g_autoptr(GMainContext) context = g_main_context_new();
    g_main_context_push_thread_default(context);
    g_autofree char *path = g_strdup_printf("/io/foxmusic/pin/p%u", g_random_int());
    reply->above = -2;
    int result = -1;
    guint registration = g_dbus_connection_register_object(bus, path, api->interfaces[0], &vtable,
                                                           reply, NULL, NULL);
    if (registration) {
        result = run_window_script(pid, action, path, context, &reply->above);
        if (result >= 0 && reply->width == 0)
            result = -3; // No unique main window yet. No action was sent.
        g_dbus_connection_unregister_object(bus, registration);
    }
    g_main_context_pop_thread_default(context);
    return result;
}
static int kwin_window(const char *action, WindowReply *reply) {
    return kwin_process(getpid(), action, reply);
}
int show_spotify(unsigned pid) {
    WindowReply reply;
    return pid && kwin_process(pid, "w.minimized=false;workspace.activeWindow=w;", &reply) >= 0;
}
// A close request is only safe with Spotify's own minimize-to-tray option enabled.
// Never retry a close on timeout: the window may already have handled it.
static int background_window(unsigned pid, gboolean close_to_tray) {
    WindowReply reply;
    const char *action = close_to_tray
        ? "if(w.closeable && !w.dialog) w.closeWindow();"
        : "if(w.minimizable) w.minimized=true;";
    return kwin_process(pid, action, &reply);
}
int background_spotify(unsigned pid, int close_to_tray) {
    if (!pid || !connect_bus())
        return -1;
    g_autoptr(GVariant) result = g_dbus_connection_call_sync(
        bus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
        "GetConnectionUnixProcessID", g_variant_new("(s)", BUS), G_VARIANT_TYPE("(u)"),
        G_DBUS_CALL_FLAGS_NO_AUTO_START, 800, NULL, NULL);
    guint owner = 0;
    if (result)
        g_variant_get(result, "(u)", &owner);
    if (owner != pid)
        return -2;
    return background_window(pid, close_to_tray);
}
int request_pin(int desired) {
    if (!g_atomic_int_get(&wayland))
        return 2;
    WindowReply reply;
    return kwin_window(desired ? "w.keepAbove=true;" : "w.keepAbove=false;", &reply);
}

static gboolean kwin_move_to(double x, double y, gboolean center) {
    char xs[G_ASCII_DTOSTR_BUF_SIZE], ys[G_ASCII_DTOSTR_BUF_SIZE];
    g_autofree char *action = g_strdup_printf(
        "const r=w.frameGeometry;"
        "w.frameGeometry={x:%s%s,y:%s%s,width:r.width,height:r.height};",
        g_ascii_dtostr(xs, sizeof xs, x), center ? "-r.width/2" : "",
        g_ascii_dtostr(ys, sizeof ys, y), center ? "-r.height/2" : "");
    WindowReply reply;
    return kwin_window(action, &reply) >= 0;
}

// Called before the GTK resize in either direction. Moving the small surface
// first also puts it back on the correct output before re-maximizing.
void mini_position(int entering) {
    static WindowReply saved;
    static gboolean valid;
    if (!g_atomic_int_get(&wayland))
        return;
    if (entering) {
        valid = kwin_window("", &saved) >= 0 && saved.width > 0 && saved.height > 0 &&
                isfinite(saved.x + saved.width) && isfinite(saved.y + saved.height);
    } else if (valid) {
        valid = FALSE;
        // KWin anchors a Wayland client's resize at the frame center.
        kwin_move_to(saved.x + saved.width / 2, saved.y + saved.height / 2, TRUE);
    }
}
static gboolean check_above(gpointer data) {
    GdkWindow *w = gtk_widget_get_window(GTK_WIDGET(window));
    gboolean above = w && (gdk_window_get_state(w) & GDK_WINDOW_STATE_ABOVE);
    fox_dispatch(above == GPOINTER_TO_INT(data) ? (above ? "pinned" : "unpinned") : "pin-failed");
    return G_SOURCE_REMOVE;
}
static void x11_pin(gboolean desired) {
    gtk_window_set_keep_above(window, desired);
    g_timeout_add(350, check_above, GINT_TO_POINTER(desired));
}
