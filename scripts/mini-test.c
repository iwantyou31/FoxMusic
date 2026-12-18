// Run in a private compositor. No Spotify, audio service or library is used.
#include "../native/bridge.c"
void fox_dispatch(const char *msg) {}
static WebKitWebView *web;
static int stage;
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
    case 0:
        if (webkit_web_view_is_loading(web)) break;
        g_print("Initial %dx%d\n", w, h);
        stage++;
        run("document.querySelector('[aria-label=\"Мини-плеер\"]').click(); true");
        set_mini(TRUE);
        break;
    case 2:
        g_print("Mini %dx%d · decorated %d\n", w, h, gtk_window_get_decorated(window));
        g_assert(!gtk_window_get_decorated(window) && w == MINI_SIDE && h == MINI_SIDE);
        g_assert_cmpint(request_pin(TRUE), ==, 1);
        stage++;
        run("const micro = document.querySelector('.micro');"
            "const overlay = document.querySelector('.micro-overlay');"
            "const hidden = getComputedStyle(overlay).opacity === '0';"
            "micro.dispatchEvent(new PointerEvent('pointerover',{bubbles:true}));"
            "hidden && innerWidth === 248 && innerHeight === 248 && "
            "getComputedStyle(document.documentElement).backgroundColor === 'rgba(0, 0, 0, 0)' "
            "&& getComputedStyle(document.querySelector('.micro-art')).opacity === '0.8'");
        break;
    case 4:
        g_assert_cmpint(request_pin(FALSE), ==, 0);
        stage++;
        run("const shown = getComputedStyle(overlay).opacity === '1';"
            "document.querySelector('[aria-label=\"Развернуть\"]').click(); shown");
        set_mini(FALSE);
        break;
    case 6:
        g_print("Restored %dx%d · decorated %d\n", w, h, gtk_window_get_decorated(window));
        g_assert(gtk_window_get_decorated(window) && w == 850 && h == 640);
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
        set_mini(TRUE);
        stage++;
        break;
    case 16:
        g_print("From maximized %dx%d\n", w, h);
        g_assert(!gtk_window_is_maximized(window) && w == MINI_SIDE && h == MINI_SIDE);
        set_mini(FALSE);
        stage++;
        break;
    case 17:
        g_assert_true(gtk_window_is_maximized(window));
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
    gtk_widget_show_all(GTK_WIDGET(window));
    g_timeout_add(450, step, NULL);
    gtk_main();
    return 0;
}
