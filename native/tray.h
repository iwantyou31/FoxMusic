static GtkWidget *items[6];
static AppIndicator *indicator;
static void activate(GtkMenuItem *item, gpointer cmd) { fox_dispatch(cmd); }
static void tray_connection(AppIndicator *indicator, gboolean connected, gpointer data) {
    fox_dispatch(connected ? "tray-up" : "tray-down");
}
static gboolean state_changed(GtkWidget *w, GdkEventWindowState *event, gpointer data) {
    if (event->changed_mask & GDK_WINDOW_STATE_ICONIFIED)
        fox_dispatch(event->new_window_state & GDK_WINDOW_STATE_ICONIFIED ? "hidden" : "visible");
    return FALSE;
}
static void mapped(GtkWidget *w, gpointer data) { fox_dispatch(data); }
static void setup_tray(const char *icon) {
    indicator = g_object_new(app_indicator_get_type(), "id", "io.foxmusic.desktop",
                             "category", "ApplicationStatus", "icon-name", icon, NULL);
    GtkWidget *menu = gtk_menu_new();
    const char *labels[] = {"Открыть FoxMusic", "Предыдущий трек",  "Воспроизведение / пауза",
                            "Следующий трек",   "Закрыть FoxMusic", "Завершить оба клиента"};
    static const char *commands[] = {"show", "Previous", "toggle", "Next", "exit", "both"};
    for (int i = 0; i < 6; i++) {
        if (i == 1 || i == 4)
            gtk_menu_shell_append(GTK_MENU_SHELL(menu), gtk_separator_menu_item_new());
        items[i] = gtk_menu_item_new_with_label(labels[i]);
        gtk_menu_shell_append(GTK_MENU_SHELL(menu), items[i]);
        gtk_widget_set_sensitive(items[i], i == 0 || i == 4);
        g_signal_connect(items[i], "activate", G_CALLBACK(activate), (gpointer)commands[i]);
    }
    gtk_widget_show_all(menu);
    app_indicator_set_menu(indicator, GTK_MENU(menu));
    g_signal_connect(indicator, "connection-changed", G_CALLBACK(tray_connection), NULL);
    app_indicator_set_status(indicator, APP_INDICATOR_STATUS_ACTIVE);
    g_signal_connect(window, "window-state-event", G_CALLBACK(state_changed), NULL);
    g_signal_connect(window, "map", G_CALLBACK(mapped), "visible");
    g_signal_connect(window, "unmap", G_CALLBACK(mapped), "hidden");
}
static void tray_state(const char *flags) {
    for (int i = 0; i < 6; i++)
        gtk_widget_set_sensitive(items[i], flags[i] == '1');
}
