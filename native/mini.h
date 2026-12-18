// Only the mini-player uses the transparent, undecorated surface.
enum { MINI_SIDE = 248 };
static struct {
    gboolean active, maximized, decorated, resizable;
    int width, height, min_width, min_height, x, y;
} mini;

static void mini_layout(void) {
    GtkWidget *widget = GTK_WIDGET(window);
    gtk_widget_set_size_request(widget, MINI_SIDE, MINI_SIDE);
    gtk_window_set_default_size(window, MINI_SIDE, MINI_SIDE);
    gtk_window_resize(window, MINI_SIDE, MINI_SIDE);
}

static gboolean mini_state(GtkWidget *widget, GdkEventWindowState *event, gpointer data) {
    if (mini.active && (event->changed_mask & GDK_WINDOW_STATE_MAXIMIZED) &&
        !(event->new_window_state & GDK_WINDOW_STATE_MAXIMIZED))
        mini_layout();
    return FALSE;
}

static gboolean remember_normal_size(GtkWidget *widget, GdkEventConfigure *event, gpointer data) {
    if (!mini.active && !gtk_window_is_maximized(window) &&
        !(gdk_window_get_state(event->window) & GDK_WINDOW_STATE_FULLSCREEN) &&
        event->width >= 360) {
        mini.width = event->width;
        mini.height = event->height;
    }
    return FALSE;
}

static gboolean restore_maximized(gpointer data) {
    if (!mini.active && mini.maximized)
        gtk_window_maximize(window);
    return G_SOURCE_REMOVE;
}

void post(const char *script);
static gboolean mini_leave(GtkWidget *widget, GdkEventCrossing *event, gpointer data) {
    if (mini.active && event->detail != GDK_NOTIFY_INFERIOR &&
        !(event->state & GDK_BUTTON1_MASK))
        post("window.dispatchEvent(new Event('fox-mini-leave'))");
    return FALSE;
}

static void setup_mini(GtkWindow *w) {
    GtkWidget *widget = GTK_WIDGET(w);
    GdkVisual *rgba = gdk_screen_get_rgba_visual(gtk_widget_get_screen(widget));
    if (rgba && !gtk_widget_get_realized(widget))
        gtk_widget_set_visual(widget, rgba);
    g_autoptr(GtkCssProvider) css = gtk_css_provider_new();
    gtk_css_provider_load_from_data(css,
        "window.fox-mini { background: transparent; border: 0; box-shadow: none; }", -1, NULL);
    gtk_style_context_add_provider(gtk_widget_get_style_context(widget), GTK_STYLE_PROVIDER(css),
                                   GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
    g_signal_connect(w, "window-state-event", G_CALLBACK(mini_state), NULL);
    g_signal_connect(w, "configure-event", G_CALLBACK(remember_normal_size), NULL);
    gtk_widget_add_events(widget, GDK_LEAVE_NOTIFY_MASK);
    g_signal_connect(w, "leave-notify-event", G_CALLBACK(mini_leave), NULL);
}

static void mini_background(GtkWidget *widget, gpointer data) {
    if (WEBKIT_IS_WEB_VIEW(widget)) {
        GdkRGBA bg = {0.06, 0.06, 0.07, mini.active ? 0 : 1};
        webkit_web_view_set_background_color(WEBKIT_WEB_VIEW(widget), &bg);
    } else if (GTK_IS_CONTAINER(widget)) {
        gtk_container_foreach(GTK_CONTAINER(widget), mini_background, NULL);
    }
}

static void set_mini(gboolean active) {
    if (active == mini.active)
        return;
    GtkWidget *widget = GTK_WIDGET(window);
    GtkStyleContext *style = gtk_widget_get_style_context(widget);
    mini.active = active;
    if (active) {
        mini.maximized = gtk_window_is_maximized(window);
        mini.decorated = gtk_window_get_decorated(window);
        mini.resizable = gtk_window_get_resizable(window);
        if (!g_atomic_int_get(&wayland))
            gtk_window_get_position(window, &mini.x, &mini.y);
        if (!mini.maximized || !mini.width)
            gtk_window_get_size(window, &mini.width, &mini.height);
        gtk_widget_get_size_request(widget, &mini.min_width, &mini.min_height);
        gtk_style_context_add_class(style, "fox-mini");
        if (mini.maximized)
            gtk_window_unmaximize(window);
        gtk_window_set_decorated(window, FALSE);
        gtk_window_set_resizable(window, FALSE);
        mini_layout();
    } else {
        gtk_style_context_remove_class(style, "fox-mini");
        gtk_window_set_resizable(window, mini.resizable);
        gtk_window_set_decorated(window, mini.decorated);
        gtk_widget_set_size_request(widget, mini.min_width, mini.min_height);
        gtk_window_set_default_size(window, mini.width, mini.height);
        gtk_window_resize(window, mini.width, mini.height);
        if (!g_atomic_int_get(&wayland))
            gtk_window_move(window, mini.x, mini.y);
        // Let GTK drop the fixed-size Wayland constraints before maximizing.
        if (mini.maximized)
            g_timeout_add(120, restore_maximized, NULL);
    }
    mini_background(widget, NULL);
}

static void move_mini(void) {
    GdkWindow *surface = gtk_widget_get_window(GTK_WIDGET(window));
    if (!mini.active || !surface)
        return;
    GdkSeat *seat = gdk_display_get_default_seat(gdk_window_get_display(surface));
    GdkDevice *pointer = seat ? gdk_seat_get_pointer(seat) : NULL;
    if (!pointer)
        return;
    GdkModifierType mask = 0;
    gdk_window_get_device_position(surface, pointer, NULL, NULL, &mask);
    if (!(mask & GDK_BUTTON1_MASK))
        return;
    gint x, y;
    gdk_device_get_position(pointer, NULL, &x, &y);
    gdk_window_begin_move_drag_for_device(surface, pointer, 1, x, y, GDK_CURRENT_TIME);
}
