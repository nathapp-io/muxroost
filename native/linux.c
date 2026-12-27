#include <gtk/gtk.h>
#include <gdk/gdkx.h>
#include <X11/XKBlib.h>
#include <dlfcn.h>
#include <stdio.h>
#include <string.h>

// AppIndicator is optional. Keep shortcut support on desktops without it.
static gpointer indicator;
static GtkWidget *menu;
static void (*set_label)(gpointer, const char *, const char *);
static void (*set_icon)(gpointer, const char *, const char *);

static void watcher(GDBusConnection *bus, const char *name, const char *owner, gpointer data) {
    puts("tray Indicator service available");
}
static void no_watcher(GDBusConnection *bus, const char *name, gpointer data) {
    puts("tray No panel watcher detected. Enable AppIndicator support.");
}

// Prefer installed theme icons. An unpacked archive has the SVGs beside
// the executable. Keep standard fallbacks for a standalone development build.
static const char *tray_icon(const char *name, const char *fallback) {
    if (gtk_icon_theme_has_icon(gtk_icon_theme_get_default(), name)) return name;
    static char path[4096];
    g_autofree char *exe = g_file_read_link("/proc/self/exe", NULL);
    if (exe) {
        g_autofree char *dir = g_path_get_dirname(exe);
        g_snprintf(path, sizeof(path), "%s/%s.svg", dir, name);
        if (g_file_test(path, G_FILE_TEST_IS_REGULAR)) return path;
    }
    return fallback;
}

static void start_tray(void) {
    void *lib = dlopen("libayatana-appindicator3.so.1", RTLD_NOW);
    if (!lib) lib = dlopen("libappindicator3.so.1", RTLD_NOW);
    if (!lib) { puts("tray Install libayatana-appindicator3-1 for tray support."); return; }
    gpointer (*create)(const char *, const char *, int) = dlsym(lib, "app_indicator_new");
    void (*set_menu)(gpointer, GtkMenu *) = dlsym(lib, "app_indicator_set_menu");
    void (*set_status)(gpointer, int) = dlsym(lib, "app_indicator_set_status");
    set_label = dlsym(lib, "app_indicator_set_label");
    set_icon = dlsym(lib, "app_indicator_set_icon_full");
    if (!create || !set_menu || !set_status || !set_label || !set_icon) {
        puts("tray Incompatible AppIndicator library"); return;
    }
    indicator = create("muxroost", tray_icon("muxroost", "utilities-terminal"), 0);
    menu = gtk_menu_new();
    set_menu(indicator, GTK_MENU(menu));
    set_status(indicator, 1);
    g_bus_watch_name(G_BUS_TYPE_SESSION, "org.kde.StatusNotifierWatcher",
                     G_BUS_NAME_WATCHER_FLAGS_NONE, watcher, no_watcher, NULL, NULL);
}

static void choose(GtkMenuItem *item, gpointer data) {
    const char *action = g_object_get_data(G_OBJECT(item), "action");
    if (!strcmp(action, "recover")) {
        // Query at click time: the monitor that hosted Mini may have gone away.
        GdkDisplay *display = gtk_widget_get_display(GTK_WIDGET(item));
        GdkMonitor *monitor = gdk_display_get_primary_monitor(display);
        if (!monitor) monitor = gdk_display_get_monitor(display, 0);
        if (monitor) {
            GdkRectangle area;
            gdk_monitor_get_workarea(monitor, &area);
            printf("recover/%d/%d/%d/%d\n", area.x, area.y, area.width, area.height);
            return;
        }
    }
    puts(action);
}

static void populate(char *line) {
    if (!indicator) return;
    char **fields = g_strsplit(g_strchomp(line), "\t", -1);
    if (g_strv_length(fields) >= 4) {
        const char *icon = !strcmp(fields[0], "attention") ? tray_icon("muxroost-attention", "dialog-warning") :
                           !strcmp(fields[0], "busy") ? tray_icon("muxroost-busy", "system-run") :
                           tray_icon("muxroost", "utilities-terminal");
        set_icon(indicator, icon, fields[3]);
        set_label(indicator, fields[1], "");
        GList *items = gtk_container_get_children(GTK_CONTAINER(menu));
        for (GList *it = items; it; it = it->next) gtk_widget_destroy(it->data);
        g_list_free(items);
        for (int i = 2; fields[i] && fields[i+1]; i += 2) {
            GtkWidget *item = gtk_menu_item_new_with_label(fields[i+1]);
            gtk_widget_set_sensitive(item, strcmp(fields[i], "-") != 0);
            g_object_set_data_full(G_OBJECT(item), "action", g_strdup(fields[i]), g_free);
            g_signal_connect(item, "activate", G_CALLBACK(choose), NULL);
            gtk_menu_shell_append(GTK_MENU_SHELL(menu), item);
            gtk_widget_show(item);
        }
    }
    g_strfreev(fields);
}

static gboolean read_line(GIOChannel *channel, GIOCondition cond, gpointer data) {
    gchar *line = NULL;
    GIOStatus status = g_io_channel_read_line(channel, &line, NULL, NULL, NULL);
    if (status == G_IO_STATUS_AGAIN) return G_SOURCE_CONTINUE;
    if (status != G_IO_STATUS_NORMAL) { gtk_main_quit(); return G_SOURCE_REMOVE; }
    populate(line);
    g_free(line);
    return G_SOURCE_CONTINUE;
}

static KeyCode keys[2];
static gboolean pressed[2];
static GdkFilterReturn shortcut(GdkXEvent *raw, GdkEvent *event, gpointer data) {
    XEvent *x = raw;
    if (x->type != KeyPress && x->type != KeyRelease) return GDK_FILTER_CONTINUE;
    for (int i = 0; i < 2; i++) {
        if (keys[i] != x->xkey.keycode) continue;
        if (x->type == KeyPress && !pressed[i]) puts(i ? "pin" : "toggle");
        pressed[i] = x->type == KeyPress;
        return GDK_FILTER_REMOVE;
    }
    return GDK_FILTER_CONTINUE;
}

static void x11_shortcuts(GdkDisplay *display, int mini, int pin) {
    Display *d = GDK_DISPLAY_XDISPLAY(display);
    Window root = DefaultRootWindow(d);
    Bool supported;
    XkbSetDetectableAutoRepeat(d, True, &supported);
    keys[0] = XKeysymToKeycode(d, mini);
    keys[1] = XKeysymToKeycode(d, pin);
    if (!keys[0] || !keys[1] || keys[0] == keys[1]) {
        puts("keys Key unavailable on this layout"); return;
    }
    unsigned int locks[] = {0, LockMask, Mod2Mask, LockMask | Mod2Mask};
    gdk_x11_display_error_trap_push(display);
    for (int i=0; i<2; ++i)
        for (unsigned int j=0; j<G_N_ELEMENTS(locks); ++j)
            XGrabKey(d, keys[i], ControlMask | Mod1Mask | locks[j], root, False,
                     GrabModeAsync, GrabModeAsync);
    if (gdk_x11_display_error_trap_pop(display)) {
        XUngrabKey(d, AnyKey, AnyModifier, root);
        XFlush(d);
        puts("keys Shortcut already taken. Choose another letter.");
        return;
    }
    gdk_window_add_filter(NULL, shortcut, NULL);
    puts("keys Global shortcuts registered on X11");
}

#define PORTAL "org.freedesktop.portal.Desktop"
#define SHORTCUTS "org.freedesktop.portal.GlobalShortcuts"
#define DESKTOP_PATH "/org/freedesktop/portal/desktop"
static char *request_path, *session;
static int letters[2];

static void request(GDBusConnection *bus, const char *method, GVariant *args) {
    GVariant *reply = g_dbus_connection_call_sync(bus, PORTAL, DESKTOP_PATH, SHORTCUTS,
        method, args, G_VARIANT_TYPE("(o)"), G_DBUS_CALL_FLAGS_NONE, 5000, NULL, NULL);
    g_clear_pointer(&request_path, g_free);
    if (!reply) { puts("keys Global shortcut portal unavailable on this desktop"); return; }
    g_variant_get(reply, "(o)", &request_path);
    g_variant_unref(reply);
}

static void portal_event(GDBusConnection *bus, const char *sender, const char *path,
                         const char *interface, const char *signal, GVariant *params, gpointer data) {
    if (!strcmp(signal,"Activated")) {
        const char *handle, *id;
        g_variant_get_child(params, 0, "&o", &handle);
        g_variant_get_child(params, 1, "&s", &id);
        if (session && !strcmp(handle,session) && (!strcmp(id,"pin") || !strcmp(id,"toggle"))) puts(id);
        return;
    }
    if (!request_path || strcmp(path,request_path)) return;
    guint response;
    GVariant *results;
    g_variant_get(params, "(u@a{sv})", &response, &results);
    if (response) puts("keys Global shortcuts declined or unavailable");
    else if (!session && g_variant_lookup(results, "session_handle", "s", &session)) {
        GVariantBuilder bindings;
        g_variant_builder_init(&bindings, G_VARIANT_TYPE("a(sa{sv})"));
        for (int i=0; i<2; ++i) {
            char trigger[24];
            snprintf(trigger,sizeof trigger,"CTRL+ALT+%c",g_ascii_tolower(letters[i]));
            GVariantBuilder props;
            g_variant_builder_init(&props, G_VARIANT_TYPE_VARDICT);
            g_variant_builder_add(&props,"{sv}","description",g_variant_new_string(i?"Toggle MuxRoost pin":"Toggle MuxRoost Mini"));
            g_variant_builder_add(&props,"{sv}","preferred_trigger",g_variant_new_string(trigger));
            g_variant_builder_add(&bindings,"(sa{sv})",i?"pin":"toggle",&props);
        }
        request(bus,"BindShortcuts",g_variant_new("(oa(sa{sv})sa{sv})",session,&bindings,"",NULL));
    } else {
        GVariant *bound = g_variant_lookup_value(results,"shortcuts",G_VARIANT_TYPE("a(sa{sv})"));
        puts(bound && g_variant_n_children(bound)==2 ? "keys Registered through the desktop portal. Desktop bindings take priority." :
                                                     "keys Check global shortcuts in desktop settings");
        if (bound) g_variant_unref(bound);
    }
    g_variant_unref(results);
}

static void wayland_shortcuts(int mini, int pin) {
    GDBusConnection *bus = g_bus_get_sync(G_BUS_TYPE_SESSION,NULL,NULL);
    if (!bus) {puts("keys Desktop bus unavailable");return;}
    letters[0]=mini; letters[1]=pin;
    g_dbus_connection_signal_subscribe(bus,PORTAL,"org.freedesktop.portal.Request","Response",
        NULL,NULL,G_DBUS_SIGNAL_FLAGS_NONE,portal_event,NULL,NULL);
    g_dbus_connection_signal_subscribe(bus,PORTAL,SHORTCUTS,"Activated",
        DESKTOP_PATH,NULL,G_DBUS_SIGNAL_FLAGS_NONE,portal_event,NULL,NULL);
    GVariantBuilder options;
    g_variant_builder_init(&options,G_VARIANT_TYPE_VARDICT);
    g_variant_builder_add(&options,"{sv}","session_handle_token",g_variant_new_string("muxroost"));
    request(bus,"CreateSession",g_variant_new("(a{sv})",&options));
}

void mux_desktop(int tray, int mini, int pin) {
    setvbuf(stdout,NULL,_IOLBF,0);
    if (!gtk_init_check(NULL,NULL)) return;
    g_set_application_name("MuxRoost");
    if (tray) start_tray();
    if (mini) {
        GdkDisplay *display = gdk_display_get_default();
        if (GDK_IS_X11_DISPLAY(display) && g_strcmp0(g_getenv("XDG_SESSION_TYPE"),"wayland"))
            x11_shortcuts(display,mini,pin);
        else wayland_shortcuts(mini,pin);
    }
    GIOChannel *input = g_io_channel_unix_new(0);
    g_io_channel_set_flags(input,G_IO_FLAG_NONBLOCK,NULL);
    g_io_add_watch(input,G_IO_IN|G_IO_HUP|G_IO_ERR,read_line,NULL);
    gtk_main();
}
