// Exercise discovery with the same callbacks as the live registry. No server,
// sound device or microphone is used. Do not supply an input until teardown.
#include <glib.h>
#include <math.h>
#include <fftw3.h>
#include <unistd.h>
#include "../native/audio.h"

static void announce(Capture *a, uint32_t id, const char *type, struct pw_properties *p) {
    global_added(a, id, 0, type, 0, &p->dict);
    pw_properties_free(p);
}
static void player(Capture *a) {
    announce(a, 35, PW_TYPE_INTERFACE_Node,
             pw_properties_new(PW_KEY_MEDIA_CLASS, "Stream/Output/Audio", PW_KEY_NODE_NAME,
                               "Spotify", PW_KEY_OBJECT_SERIAL, "102", NULL));
}
static void output(Capture *a) {
    announce(a, 61, PW_TYPE_INTERFACE_Port,
             pw_properties_new(PW_KEY_NODE_ID, "35", PW_KEY_PORT_DIRECTION, "out", NULL));
}
int main(void) {
    Capture a = {.outputs = g_hash_table_new(g_direct_hash, g_direct_equal)};
    output(&a);
    announce(
        &a, 35, PW_TYPE_INTERFACE_Node,
        pw_properties_new(PW_KEY_MEDIA_CLASS, "Audio/Source", PW_KEY_NODE_NAME, "Spotify", NULL));
    g_assert_cmpuint(a.spotify, ==, 0);
    player(&a);
    g_assert_cmpuint(a.output, ==, 61);
    global_removed(&a, 61);
    g_assert_cmpuint(a.output, ==, 0);
    global_removed(&a, 35);
    a.serial = 101;
    player(&a);
    g_assert_cmpuint(a.spotify, ==, 0);
    a.serial = 102;
    player(&a);
    output(&a);
    g_assert_cmpuint(a.output, ==, 61);
    global_removed(&a, 35);
    g_assert_cmpuint(a.output, ==, 0);
    // An ambiguous node is accepted only by explicit serial, never by its name.
    a.serial = 667;
    announce(&a, 75, PW_TYPE_INTERFACE_Node,
             pw_properties_new(PW_KEY_MEDIA_CLASS, "Audio/Source", PW_KEY_NODE_NAME, "audio-src",
                               PW_KEY_OBJECT_SERIAL, "667", NULL));
    g_assert_cmpuint(a.spotify, ==, 0);
    announce(&a, 76, PW_TYPE_INTERFACE_Node,
             pw_properties_new(PW_KEY_MEDIA_CLASS, "Stream/Output/Audio", PW_KEY_NODE_NAME,
                               "audio-src", PW_KEY_OBJECT_SERIAL, "668", NULL));
    g_assert_cmpuint(a.spotify, ==, 0);
    announce(&a, 77, PW_TYPE_INTERFACE_Node,
             pw_properties_new(PW_KEY_MEDIA_CLASS, "Stream/Output/Audio", PW_KEY_NODE_NAME,
                               "audio-src", PW_KEY_OBJECT_SERIAL, "667", NULL));
    announce(&a, 90, PW_TYPE_INTERFACE_Port,
             pw_properties_new(PW_KEY_NODE_ID, "77", PW_KEY_PORT_DIRECTION, "out", NULL));
    g_assert_cmpuint(a.spotify, ==, 77);
    g_assert_cmpuint(a.output, ==, 90);
    g_hash_table_unref(a.outputs);
    return 0;
}
