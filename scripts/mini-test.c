// Run in a private compositor. No Spotify, audio service or library is used.
#include "../native/bridge.c"
void fox_dispatch(const char *msg) {}
static WebKitWebView *web;
static int stage = -3;
static WindowReply origin;
static int closes;
static gboolean tray_close(GtkWidget *widget, GdkEvent *event, gpointer data) {
    closes++;
    gtk_widget_hide(widget);
    return TRUE;
}
static void check_position(double x, double y) {
    WindowReply frame;
    g_assert_cmpint(kwin_window("", &frame), >=, 0);
    g_print("KWin (%.1f, %.1f) expected (%.1f, %.1f)\n", frame.x, frame.y, x, y);
    g_assert_cmpfloat_with_epsilon(frame.x, x, 1);
    g_assert_cmpfloat_with_epsilon(frame.y, y, 1);
}
static void check_js(GObject *obj, GAsyncResult *res, gpointer data) {
    g_autoptr(GError) err = NULL;
    g_autoptr(JSCValue) result = webkit_web_view_evaluate_javascript_finish(web, res, &err);
    g_assert_no_error(err);
    g_assert_true(jsc_value_to_boolean(result));
    stage++;
}
static void run(const char *s) {
    webkit_web_view_evaluate_javascript(web, s, -1, NULL, NULL, NULL, check_js, NULL);
}
static gboolean step(gpointer data) {
    int w, h;
    gtk_window_get_size(window, &w, &h);
    switch (stage) {
    case -3:
        // Our test window stands in for the freshly launched Spotify process.
        if (webkit_web_view_is_loading(web)) break;
        g_assert_cmpint(background_spotify(getpid() + 1, TRUE), ==, -2);
        g_assert_cmpint(background_spotify(getpid(), FALSE), >=, 0);
        g_assert_cmpint(kwin_window("w.keepAbove=w.minimized;", &origin), ==, 1);
        g_assert_true(show_spotify(getpid()));
        g_assert_cmpint(kwin_window("w.keepAbove=false;", &origin), ==, 0);
        g_assert_cmpint(closes, ==, 0);
        g_assert_cmpint(background_spotify(getpid(), TRUE), >=, 0);
        stage++;
        break;
    case -2:
        g_assert_cmpint(closes, ==, 1);
        g_assert_false(gtk_widget_get_visible(GTK_WIDGET(window)));
        gtk_widget_show(GTK_WIDGET(window));
        g_print("KWin · close to tray OK\n");
        stage++;
        break;
    case -1:
        if (webkit_web_view_is_loading(web)) break;
        g_assert_cmpint(closes, ==, 1);
        g_assert_true(kwin_move_to(91, 63, FALSE));
        stage++;
        break;
    case 0:
        check_position(91, 63);
        g_print("Initial %dx%d\n", w, h);
        g_assert_cmpint(kwin_window("", &origin), >=, 0);
        mini_position(TRUE);
        stage++;
        run("const sparks = document.querySelectorAll('.sparks i');"
            "const displayReady = [...document.fonts].some(f => f.status === 'loaded' && "
            "['FoxBenzin','FoxUnbounded'].includes(f.family));"
            "document.querySelector('[aria-label=\"Мини-плеер\"]').click(); "
            "displayReady && sparks.length === 64");
        set_mini(TRUE);
        break;
    case 2:
        g_print("Mini %dx%d · decorated %d\n", w, h, gtk_window_get_decorated(window));
        g_assert(!gtk_window_get_decorated(window) && w == MINI_SIDE && h == MINI_SIDE);
        g_assert_cmpint(request_pin(TRUE), ==, 1);
        g_assert_true(kwin_move_to(1010, 570, FALSE));
        stage++;
        run("const micro = document.querySelector('.micro');"
            "const overlay = document.querySelector('.micro-overlay');"
            "const hidden = getComputedStyle(overlay).opacity === '0';"
            "micro.dispatchEvent(new PointerEvent('pointerover',{bubbles:true}));"
            "hidden && innerWidth === 248 && innerHeight === 248 && "
            "getComputedStyle(micro).clipPath.includes('14px') && "
            "getComputedStyle(document.documentElement).backgroundColor === 'rgba(0, 0, 0, 0)' "
            "&& getComputedStyle(document.querySelector('.micro-art')).opacity === '0.8'");
        break;
    case 4:
        check_position(1010, 570);
        g_assert_cmpint(request_pin(FALSE), ==, 0);
        mini_position(FALSE);
        stage++;
        run("const shown = getComputedStyle(overlay).opacity === '1';"
            "document.querySelector('[aria-label=\"Развернуть\"]').click(); shown");
        set_mini(FALSE);
        break;
    case 6:
        g_print("Restored %dx%d · decorated %d\n", w, h, gtk_window_get_decorated(window));
        g_assert(gtk_window_get_decorated(window) && w == 850 && h == 640);
        check_position(origin.x, origin.y);
        stage++;
        run("document.querySelector('[aria-label=\"Настройки визуализатора\"]').click(); true");
        break;
    case 8:
        stage++;
        run("document.querySelector('[aria-label=\"Режим визуализации\"]').click(); true");
        break;
    case 10:
        stage++;
        run("const opts = document.querySelectorAll('[role=option]'); "
            "if(opts.length !== 5 || !opts[1].getBoundingClientRect().height) throw Error('options');"
            "opts[1].click(); true");
        break;
    case 12:
        stage++;
        run("document.querySelector('.choice-trigger').textContent.includes('Волна')");
        break;
    case 14:
        gtk_window_maximize(window);
        stage++;
        break;
    case 15:
        g_assert_true(gtk_window_is_maximized(window));
        g_assert_cmpint(kwin_window("", &origin), >=, 0);
        mini_position(TRUE);
        set_mini(TRUE);
        stage++;
        break;
    case 16:
        g_print("From maximized %dx%d\n", w, h);
        g_assert(!gtk_window_is_maximized(window) && w == MINI_SIDE && h == MINI_SIDE);
        g_assert_true(kwin_move_to(700, 500, FALSE));
        stage++;
        break;
    case 17:
        check_position(700, 500);
        mini_position(FALSE);
        set_mini(FALSE);
        stage++;
        break;
    case 18:
        g_assert_true(gtk_window_is_maximized(window));
        check_position(origin.x, origin.y);
        g_print("WebKitGTK · OK\n");
        gtk_main_quit();
        return G_SOURCE_REMOVE;
    }
    return G_SOURCE_CONTINUE;
}
int main(int argc, char **argv) {
    gtk_init(&argc, &argv);
    window = GTK_WINDOW(gtk_window_new(GTK_WINDOW_TOPLEVEL));
    gtk_window_set_default_size(window, 850, 640);
    gtk_widget_set_size_request(GTK_WIDGET(window), 360, 136);
    setup_mini(window);
    g_atomic_int_set(&wayland, TRUE);
    web = WEBKIT_WEB_VIEW(webkit_web_view_new());
    gtk_container_add(GTK_CONTAINER(window), GTK_WIDGET(web));
    g_autofree char *html = NULL;
    g_assert(g_file_get_contents("dist/standalone.html", &html, NULL, NULL));
    webkit_web_view_load_html(web, html, NULL);
    g_assert_true(connect_bus());
    g_assert_cmpstr(g_getenv("WAYLAND_DISPLAY"), ==, "fox-test");
    g_autoptr(GVariant) name = g_dbus_connection_call_sync(bus, "org.freedesktop.DBus",
        "/org/freedesktop/DBus", "org.freedesktop.DBus", "RequestName",
        g_variant_new("(su)", BUS, 4u), G_VARIANT_TYPE("(u)"), 0, 1000, NULL, NULL);
    guint result = 0;
    g_variant_get(name, "(u)", &result);
    g_assert_cmpuint(result, ==, 1);
    g_signal_connect(window, "delete-event", G_CALLBACK(tray_close), NULL);
    gtk_widget_show_all(GTK_WIDGET(window));
    g_timeout_add(450, step, NULL);
    gtk_main();
    return 0;
}
