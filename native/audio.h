#include <pipewire/pipewire.h>
#include <pipewire/filter.h>
#include <stdatomic.h>
#define FFT_N 4096
typedef struct {
    struct pw_thread_loop *loop;
    struct pw_context *ctx;
    struct pw_core *core;
    struct pw_registry *registry;
    struct pw_filter *filter;
    struct spa_hook registry_listener, filter_listener;
    struct pw_proxy *link;
    // Keep ports until their node arrives. Registry notifications can arrive
    // before the filter is bound, or in a different order after a route change.
    GHashTable *outputs;
    uint32_t spotify, output, input, scope;
    uint64_t serial;
    char port_name[64];
    void *port;
    atomic_flag busy;
    float ring[FFT_N];
    size_t cursor, read;
    int rate;
} Capture;
static void capture_process(void *data, struct spa_io_position *position) {
    Capture *a = data;
    size_t n = position->clock.duration;
    float *in = pw_filter_get_dsp_buffer(a->port, n);
    // Never block the audio thread on FFT or UI work.
    if (!in || atomic_flag_test_and_set_explicit(&a->busy, memory_order_acquire))
        return;
    a->rate = position->clock.rate.denom;
    for (size_t i = 0; i < n; ++i)
        a->ring[a->cursor++ % FFT_N] = in[i];
    atomic_flag_clear_explicit(&a->busy, memory_order_release);
}
static const struct pw_filter_events filter_events = {.version = PW_VERSION_FILTER_EVENTS,
                                                      .process = capture_process};

static gboolean is_spotify(const struct spa_dict *props, uint64_t serial) {
    if (g_strcmp0(spa_dict_lookup(props, PW_KEY_MEDIA_CLASS), "Stream/Output/Audio"))
        return FALSE;
    const char *number = spa_dict_lookup(props, PW_KEY_OBJECT_SERIAL);
    if (serial)
        return number && g_ascii_strtoull(number, NULL, 10) == serial;
    const char *keys[] = {PW_KEY_NODE_NAME, PW_KEY_APP_NAME, PW_KEY_APP_PROCESS_BINARY};
    for (size_t i = 0; i < G_N_ELEMENTS(keys); i++) {
        const char *value = spa_dict_lookup(props, keys[i]);
        if (value && !g_ascii_strcasecmp(value, "spotify"))
            return TRUE;
    }
    return FALSE;
}
static void link_scope(Capture *a) {
    if (a->link || !a->spotify)
        return;
    if (!a->output) {
        GHashTableIter iter;
        gpointer key, value;
        g_hash_table_iter_init(&iter, a->outputs);
        while (g_hash_table_iter_next(&iter, &key, &value)) {
            if (GPOINTER_TO_UINT(value) == a->spotify) {
                a->output = GPOINTER_TO_UINT(key);
                break;
            }
        }
    }
    if (!a->input || !a->scope || !a->output)
        return;
    struct pw_properties *p =
        pw_properties_new(PW_KEY_LINK_PASSIVE, "true", PW_KEY_OBJECT_LINGER, "false", NULL);
    pw_properties_setf(p, PW_KEY_LINK_OUTPUT_PORT, "%u", a->output);
    pw_properties_setf(p, PW_KEY_LINK_OUTPUT_NODE, "%u", a->spotify);
    pw_properties_setf(p, PW_KEY_LINK_INPUT_PORT, "%u", a->input);
    pw_properties_setf(p, PW_KEY_LINK_INPUT_NODE, "%u", a->scope);
    a->link = pw_core_create_object(a->core, "link-factory", PW_TYPE_INTERFACE_Link,
                                    PW_VERSION_LINK, &p->dict, 0);
    pw_properties_free(p);
}
static void global_added(void *data, uint32_t id, uint32_t permissions, const char *type,
                         uint32_t version, const struct spa_dict *props) {
    Capture *a = data;
    if (!props)
        return;
    if (!strcmp(type, PW_TYPE_INTERFACE_Node) && !a->spotify && is_spotify(props, a->serial)) {
        a->spotify = id;
        link_scope(a);
        return;
    }
    if (strcmp(type, PW_TYPE_INTERFACE_Port))
        return;
    const char *owner = spa_dict_lookup(props, PW_KEY_NODE_ID);
    if (!owner)
        return;
    uint32_t node = atoi(owner);
    if (g_strcmp0(spa_dict_lookup(props, PW_KEY_PORT_DIRECTION), "out") == 0) {
        g_hash_table_insert(a->outputs, GUINT_TO_POINTER(id), GUINT_TO_POINTER(node));
    } else if (g_strcmp0(spa_dict_lookup(props, PW_KEY_PORT_NAME), a->port_name) == 0) {
        a->input = id;
        a->scope = node;
    }
    link_scope(a);
}
static void global_removed(void *data, uint32_t id) {
    Capture *a = data;
    g_hash_table_remove(a->outputs, GUINT_TO_POINTER(id));
    if (id == a->spotify || id == a->output || id == a->input) {
        if (a->link)
            pw_proxy_destroy(a->link);
        a->link = NULL;
        a->output = 0;
        if (id == a->spotify)
            a->spotify = 0;
        if (id == a->input)
            a->input = 0;
        link_scope(a);
    }
}
static const struct pw_registry_events registry_events = {
    .version = PW_VERSION_REGISTRY_EVENTS, .global = global_added, .global_remove = global_removed};
void capture_close(Capture *a) {
    if (!a)
        return;
    if (a->loop)
        pw_thread_loop_stop(a->loop);
    if (a->link)
        pw_proxy_destroy(a->link);
    if (a->registry)
        pw_proxy_destroy((struct pw_proxy *)a->registry);
    if (a->filter)
        pw_filter_destroy(a->filter);
    if (a->core)
        pw_core_disconnect(a->core);
    if (a->ctx)
        pw_context_destroy(a->ctx);
    if (a->loop)
        pw_thread_loop_destroy(a->loop);
    g_hash_table_unref(a->outputs);
    free(a);
}
Capture *capture_start(uint64_t serial) {
    static gboolean initialized = FALSE;
    if (!initialized) {
        pw_init(NULL, NULL);
        initialized = TRUE;
    }
    Capture *a = calloc(1, sizeof(Capture));
    a->outputs = g_hash_table_new(g_direct_hash, g_direct_equal);
    a->serial = serial;
    atomic_flag_clear(&a->busy);
    g_snprintf(a->port_name, sizeof(a->port_name), "fox_scope_%d", getpid());
    a->loop = pw_thread_loop_new("fox-scope", NULL);
    if (!a->loop)
        goto fail;
    a->ctx = pw_context_new(pw_thread_loop_get_loop(a->loop), NULL, 0);
    if (!a->ctx)
        goto fail;
    a->core = pw_context_connect(a->ctx, NULL, 0);
    if (!a->core)
        goto fail;
    a->filter = pw_filter_new(
        a->core, "FoxMusic Spectrum",
        pw_properties_new(PW_KEY_NODE_NAME, "foxmusic.scope", PW_KEY_MEDIA_CLASS,
                          "Stream/Input/Audio", PW_KEY_NODE_AUTOCONNECT, "false",
                          "node.dont-fallback", "true", PW_KEY_NODE_DONT_RECONNECT, "true", NULL));
    if (!a->filter)
        goto fail;
    pw_filter_add_listener(a->filter, &a->filter_listener, &filter_events, a);
    a->port = pw_filter_add_port(a->filter, PW_DIRECTION_INPUT, PW_FILTER_PORT_FLAG_MAP_BUFFERS, 1,
                                 pw_properties_new(PW_KEY_FORMAT_DSP, "32 bit float mono audio",
                                                   PW_KEY_PORT_NAME, a->port_name, NULL),
                                 NULL, 0);
    if (!a->port || pw_filter_connect(a->filter, PW_FILTER_FLAG_RT_PROCESS, NULL, 0) < 0)
        goto fail;
    a->registry = pw_core_get_registry(a->core, PW_VERSION_REGISTRY, 0);
    if (!a->registry)
        goto fail;
    pw_registry_add_listener(a->registry, &a->registry_listener, &registry_events, a);
    if (pw_thread_loop_start(a->loop) < 0)
        goto fail;
    return a;
fail:
    capture_close(a);
    return NULL;
}
int capture_status(Capture *a) {
    if (!a)
        return 0;
    pw_thread_loop_lock(a->loop);
    int status = !a->spotify ? 1 : !a->output ? 2 : !a->input ? 3 : !a->link ? 4 : 5;
    pw_thread_loop_unlock(a->loop);
    return status;
}
int capture_read(Capture *a, float *buf) {
    int rate = 0;
    if (atomic_flag_test_and_set_explicit(&a->busy, memory_order_acquire))
        return 0;
    if (a->cursor != a->read) {
        a->read = a->cursor;
        for (size_t i = 0; i < FFT_N; ++i)
            buf[i] = a->ring[(a->cursor + i) % FFT_N];
        rate = a->rate;
    }
    atomic_flag_clear_explicit(&a->busy, memory_order_release);
    return rate;
}
void spectrum(const float *pcm, int rate, int bands, float *result) {
    static float input[FFT_N], window[FFT_N];
    static fftwf_complex output[FFT_N / 2 + 1];
    static fftwf_plan plan;
    if (!plan) {
        plan = fftwf_plan_dft_r2c_1d(FFT_N, input, output, FFTW_ESTIMATE);
        for (int i = 0; i < FFT_N; i++)
            window[i] = 0.5f - 0.5f * cosf(2 * M_PI * i / (FFT_N - 1));
    }
    for (int i = 0; i < FFT_N; i++)
        input[i] = window[i] * pcm[i];
    fftwf_execute(plan);
    for (int i = 0; i < bands; i++) {
        int start = MAX(1, (int)(32 * powf(500, i / (float)bands) * FFT_N / rate));
        int end = MIN(FFT_N / 2,
                      MAX(start + 1, (int)(32 * powf(500, (i + 1) / (float)bands) * FFT_N / rate)));
        float peak = 0;
        for (int k = start; k < end; k++)
            peak = MAX(peak, hypotf(output[k][0], output[k][1]));
        result[i] = CLAMP((20 * log10f(peak * 4 / FFT_N + 1e-8f) + 72) / 72, 0, 1);
    }
}
