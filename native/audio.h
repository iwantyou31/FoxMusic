#include <pipewire/pipewire.h>
#include <pipewire/filter.h>
#define FFT_N 4096
typedef struct {
    struct pw_thread_loop *loop;
    struct pw_context *ctx;
    struct pw_core *core;
    struct pw_registry *registry;
    struct pw_filter *filter;
    struct spa_hook registry_listener, filter_listener;
    struct pw_proxy *link;
    uint32_t spotify, output, input;
    void *port;
    float ring[FFT_N];
    size_t cursor, read;
    int rate;
} Capture;
static void capture_process(void *data, struct spa_io_position *position) {
    Capture *a = data;
    size_t n = position->clock.duration;
    float *in = pw_filter_get_dsp_buffer(a->port, n);
    if (!in)
        return;
    a->rate = position->clock.rate.denom;
    for (size_t i = 0; i < n; ++i)
        a->ring[a->cursor++ % FFT_N] = in[i];
}
static const struct pw_filter_events filter_events = {.version = PW_VERSION_FILTER_EVENTS,
                                                      .process = capture_process};
static void global_added(void *data, uint32_t id, uint32_t permissions, const char *type,
                         uint32_t version, const struct spa_dict *props) {
    Capture *a = data;
    if (!props)
        return;
#define PROP(key) spa_dict_lookup(props, key)
    if (!strcmp(type, PW_TYPE_INTERFACE_Node) && !a->spotify &&
        g_strcmp0(PROP(PW_KEY_MEDIA_CLASS), "Stream/Output/Audio") == 0) {
        const char *name = PROP(PW_KEY_NODE_NAME), *app = PROP(PW_KEY_APP_NAME),
                   *binary = PROP(PW_KEY_APP_PROCESS_BINARY);
        if ((name && !g_ascii_strcasecmp(name, "spotify")) ||
            (app && !g_ascii_strcasecmp(app, "spotify")) || (binary && !strcmp(binary, "spotify")))
            a->spotify = id;
    }
    if (strcmp(type, PW_TYPE_INTERFACE_Port) || !PROP(PW_KEY_NODE_ID))
        return;
    uint32_t node = atoi(PROP(PW_KEY_NODE_ID));
    if (a->spotify && node == a->spotify && !a->output &&
        g_strcmp0(PROP(PW_KEY_PORT_DIRECTION), "out") == 0)
        a->output = id;
    if (node == pw_filter_get_node_id(a->filter) &&
        g_strcmp0(PROP(PW_KEY_PORT_NAME), "fox_scope") == 0)
        a->input = id;
#undef PROP
    if (!a->input || !a->output || a->link)
        return;
    struct pw_properties *p =
        pw_properties_new(PW_KEY_LINK_PASSIVE, "true", PW_KEY_OBJECT_LINGER, "false", NULL);
    pw_properties_setf(p, PW_KEY_LINK_OUTPUT_PORT, "%u", a->output);
    pw_properties_setf(p, PW_KEY_LINK_OUTPUT_NODE, "%u", a->spotify);
    pw_properties_setf(p, PW_KEY_LINK_INPUT_PORT, "%u", a->input);
    pw_properties_setf(p, PW_KEY_LINK_INPUT_NODE, "%u", pw_filter_get_node_id(a->filter));
    a->link = pw_core_create_object(a->core, "link-factory", PW_TYPE_INTERFACE_Link,
                                    PW_VERSION_LINK, &p->dict, 0);
    pw_properties_free(p);
}
static void global_removed(void *data, uint32_t id) {
    Capture *a = data;
    if (id == a->spotify || id == a->output) {
        if (a->link)
            pw_proxy_destroy(a->link);
        a->link = NULL;
        a->output = 0;
        if (id == a->spotify)
            a->spotify = 0;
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
    free(a);
}
Capture *capture_start(void) {
    static gboolean initialized = FALSE;
    if (!initialized) {
        pw_init(NULL, NULL);
        initialized = TRUE;
    }
    Capture *a = calloc(1, sizeof(Capture));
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
                                                   PW_KEY_PORT_NAME, "fox_scope", NULL),
                                 NULL, 0);
    if (!a->port || pw_filter_connect(a->filter, PW_FILTER_FLAG_NONE, NULL, 0) < 0)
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
int capture_read(Capture *a, float *buf) {
    int rate = 0;
    pw_thread_loop_lock(a->loop);
    if (a->cursor != a->read) {
        a->read = a->cursor;
        for (size_t i = 0; i < FFT_N; ++i)
            buf[i] = a->ring[(a->cursor + i) % FFT_N];
        rate = a->rate;
    }
    pw_thread_loop_unlock(a->loop);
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
