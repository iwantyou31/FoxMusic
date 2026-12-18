#include <gdk/gdkwayland.h>
#include <unistd.h>

// GTK cannot request "above" on xdg-shell. Ask KWin only for this process's
// window, without installing a KWin rule. Run D-Bus calls on the Rust worker.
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
static void pin_ack(GDBusConnection *conn, const char *sender, const char *path, const char *iface,
                    const char *method, GVariant *args, GDBusMethodInvocation *inv, gpointer data) {
    gboolean above;
    g_variant_get(args, "(b)", &above);
    *(int *)data = above ? 1 : 0;
    g_dbus_method_invocation_return_value(inv, NULL);
}
static gboolean pin_timeout(gpointer data) {
    *(int *)data = -1;
    return G_SOURCE_REMOVE;
}
static int script_pin(gboolean desired, const char *path, GMainContext *context, int *confirmed) {
    g_autofree char *plugin = g_uuid_string_random();
    g_autofree char *file = g_strdup_printf("%s/foxmusic-%s.js", g_get_user_runtime_dir(), plugin);
    g_autofree char *source = g_strdup_printf(
        "const own=workspace.windowList().filter(w=>w.pid===%d && w.normalWindow);\n"
        "if(own.length===1){const w=own[0]; w.keepAbove=%s;\n"
        "callDBus('%s','%s','" PIN_IFACE "','Confirm',w.keepAbove);}\n",
        getpid(), desired ? "true" : "false", g_dbus_connection_get_unique_name(bus), path);
    if (!g_file_set_contents_full(file, source, -1, G_FILE_SET_CONTENTS_CONSISTENT, 0600, NULL))
        return -1;
    g_autoptr(GVariant) loaded =
        kwin("/Scripting", SCRIPTING, "loadScript", g_variant_new("(ss)", file, plugin));
    gint id = -1;
    if (loaded)
        g_variant_get(loaded, "(i)", &id);
    if (id >= 0) {
        g_autofree char *obj = g_strdup_printf("/Scripting/Script%d", id);
        g_autoptr(GVariant) ran = kwin(obj, "org.kde.kwin.Script", "run", NULL);
        if (ran) {
            g_autoptr(GSource) timeout = g_timeout_source_new(900);
            g_source_set_callback(timeout, pin_timeout, confirmed, NULL);
            g_source_attach(timeout, context);
            while (*confirmed == -2)
                g_main_context_iteration(context, TRUE);
            g_source_destroy(timeout);
        }
        g_autoptr(GVariant) unloaded =
            kwin("/Scripting", SCRIPTING, "unloadScript", g_variant_new("(s)", plugin));
    }
    unlink(file);
    return *confirmed < 0 ? -1 : *confirmed;
}
int request_pin(int desired) {
    if (!g_atomic_int_get(&wayland))
        return 2;
    if (!connect_bus())
        return -1;
    static const GDBusInterfaceVTable vtable = {.method_call = pin_ack};
    g_autoptr(GDBusNodeInfo) api =
        g_dbus_node_info_new_for_xml("<node><interface name='" PIN_IFACE "'><method name='Confirm'>"
                                     "<arg type='b' direction='in'/></method></interface></node>",
                                     NULL);
    g_autoptr(GMainContext) context = g_main_context_new();
    g_main_context_push_thread_default(context);
    g_autofree char *path = g_strdup_printf("/io/foxmusic/pin/p%u", g_random_int());
    int state = -2, result = -1;
    guint registration = g_dbus_connection_register_object(bus, path, api->interfaces[0], &vtable,
                                                           &state, NULL, NULL);
    if (registration) {
        result = script_pin(desired, path, context, &state);
        g_dbus_connection_unregister_object(bus, registration);
    }
    g_main_context_pop_thread_default(context);
    return result;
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
