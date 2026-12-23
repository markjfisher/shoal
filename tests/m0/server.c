// Test-only private daemon. No connection to an upstream server or device enumeration.
#include <pipewire/impl.h>
#include <stdio.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <unistd.h>

static struct pw_context *context;
static struct pw_impl_node *temporary, *capture, *partner, *collision;
static int mark_physical(void *data, struct pw_impl_port *port)
{
    return pw_impl_port_update_properties(
               port, &SPA_DICT_ITEMS(SPA_DICT_ITEM("port.physical", "true"))) < 0
               ? -1
               : 0;
}
static uint32_t device_id;
static struct pw_impl_node *silent_sink;
static const char *playback_target;

static struct pw_impl_node *adapter(const char *name, const char *class, bool capture)
{
    struct pw_properties *props = pw_properties_new(
        "factory.name", "support.null-audio-sink", "node.name", name, "node.description",
        "Test endpoint", "media.class", class, "audio.position",
        capture ? "[ AUX0 AUX1 AUX2 ]" : "[ FL FR ]", "adapter.auto-port-config",
        "{ mode = dsp monitor = true position = preserve }", NULL);
    if (capture) {
        pw_properties_setf(props, "device.id", "%u", device_id);
        pw_properties_set(props, "device.profile.name", "pro-audio");
    }
    if (strcmp(class, "Stream/Output/Audio") == 0) {
        pw_properties_set(props, "application.id", "org.shoal.fixture");
        pw_properties_set(props, "media.name", name);
    }
    if (strcmp(name, "browser") == 0) {
        if (playback_target)
            pw_properties_set(props, "target.object", playback_target);
        pw_properties_set(props, "application.id", NULL);
        pw_properties_set(props, "application.name", "Browser");
        pw_properties_set(props, "application.process.binary", "browser");
        pw_properties_set(props, "media.name", "Playback");
    }
    struct pw_impl_node *node = pw_impl_factory_create_object(
        pw_context_find_factory(context, "adapter"), NULL, PW_TYPE_INTERFACE_Node, PW_VERSION_NODE,
        props, SPA_ID_INVALID);
    if (!node) {
        perror("adapter");
        exit(1);
    }
    if (!strcmp(name, "null_sink"))
        silent_sink = node;
    return node;
}

// Synchronous audit also sees globals too short-lived for a snapshot.
static FILE *audit;
static atomic_uint xruns;
static struct counter { uint32_t id; atomic_uint count; } per_node[128];
#ifdef SHOAL_D5_AUDIT
#include "../d5/driver.h"
#endif
static void xrun(void *data)
{
    atomic_fetch_add(&xruns, 1);
    atomic_fetch_add(&((struct counter *)data)->count, 1);
}
static const struct pw_impl_node_rt_events node_events = {
    .version = PW_VERSION_IMPL_NODE_RT_EVENTS, .xrun = xrun,
#ifdef SHOAL_D5_AUDIT
    .start = started, .complete = completed, .incomplete = incomplete,
#endif
};
static struct spa_hook monitors[SPA_N_ELEMENTS(per_node)];
static size_t used;
static int monitor(void *data, struct pw_global *global)
{
    if (getenv("SHOAL_AUDIO_TEST") && !strcmp(pw_global_get_type(global), PW_TYPE_INTERFACE_Node)) {
        if (used == SPA_N_ELEMENTS(monitors))
            exit(1);
        per_node[used].id = pw_global_get_id(global);
        pw_impl_node_add_rt_listener(pw_global_get_object(global), &monitors[used], &node_events,
                                     &per_node[used]);
        used++;
    }
    return 0;
}
static void added(void *data, struct pw_global *global)
{
    monitor(NULL, global);
#ifdef SHOAL_D5_AUDIT
    watch_link(global);
#endif
    fprintf(audit, "+ %u %s\n", pw_global_get_id(global), pw_global_get_type(global));
}
static void removed(void *data, struct pw_global *global)
{
#ifdef SHOAL_D5_AUDIT
    if (!strcmp(pw_global_get_type(global), PW_TYPE_INTERFACE_Link))
        record_event(pw_global_get_id(global), 'R');
#endif
    fprintf(audit, "- %u %s\n", pw_global_get_id(global), pw_global_get_type(global));
}
static const struct pw_context_events events = {
    .version = PW_VERSION_CONTEXT_EVENTS,
    .global_added = added,
    .global_removed = removed,
};

static void command(void *data, int fd, uint32_t mask)
{
    char c;
    if (read(fd, &c, 1) != 1)
        exit(0);
    switch (c) {
#ifdef SHOAL_D5_AUDIT
    case '~':
        // Restart the private daemon with its originally granted PID.
        execl("/proc/self/exe", "server", "--await-restart", (char *)NULL);
        exit(1);
    case 'D':
        observations();
        break;
#endif
    case 'X':
        for (size_t i = 0; i < used; i++)
            printf("= %u %u\n", per_node[i].id, atomic_load(&per_node[i].count));
        break;
    case 'x':
        printf("= %u xruns\n", atomic_load(&xruns));
        break;
    case 'a':
        // Drain the audit synchronously between controller operations.
        rewind(audit);
        int ch;
        while ((ch = fgetc(audit)) != EOF)
            putchar(ch);
        if (ftruncate(fileno(audit), 0) < 0)
            exit(1);
        rewind(audit);
        break;
    case 's': {
        struct pw_impl_device *device = pw_context_create_device(
            context,
            pw_properties_new("device.serial", "SHOAL-FIXTURE-01", "device.name", "m0-device", "device.description", "Synthetic",
                              "media.class", "Audio/Device", NULL),
            0);
        if (!device || pw_impl_device_register(device, NULL) < 0)
            exit(1);
        device_id = pw_global_get_id(pw_impl_device_get_global(device));
        capture = adapter("capture", "Audio/Source/Virtual", true);
        const char *sinks[] = {"null_sink",     "games_sink",       "music_sink", "desktop_sink",
                               "chrome_sink",   "discord_sink",     "slack_sink", "master_sink",
                               "recorder_sink", "master_gain_input"};
#ifdef SHOAL_SWAP_SOURCES
        const char *sources[] = {"discord_mic_sink", "mic_sink", "transcribe_sink"};
#else
        const char *sources[] = {"mic_sink", "discord_mic_sink", "transcribe_sink"};
#endif
        for (size_t i = 0; i < SPA_N_ELEMENTS(sinks); i++)
            adapter(sinks[getenv("SHOAL_REVERSE") ? SPA_N_ELEMENTS(sinks)-1-i : i], "Audio/Sink", false);
        for (size_t i = 0; i < SPA_N_ELEMENTS(sources); i++)
            adapter(sources[i], "Audio/Source/Virtual", false);
        adapter("master_gain_output", "Audio/Source", false);
        for (int i = 0; i < 6; i++) {
            char name[16];
            snprintf(name, sizeof name, "app%d", getenv("SHOAL_REVERSE") ? 5-i : i);
            adapter(name, "Stream/Output/Audio", false);
        }
        break;
    }
    case 'h': {
        struct pw_impl_device *idle = pw_context_create_device(
            context,
            pw_properties_new("device.name", "m1-idle", "device.description", "Spare interface",
                              "media.class", "Audio/Device", NULL),
            0);
        if (!idle || pw_impl_device_register(idle, NULL) < 0 ||
            pw_impl_node_for_each_port(capture, PW_DIRECTION_OUTPUT, mark_physical, NULL) < 0)
            exit(1);
        break;
    }
    case 'V':
        pw_impl_node_destroy(capture);
        capture = NULL;
        break;
    case 'W':
        temporary = adapter("occupy", "Audio/Sink", false);
        capture = adapter("capture", "Audio/Source/Virtual", true);
        break;
    case '?':
        pw_impl_node_update_properties(capture,
                                       &SPA_DICT_ITEMS(SPA_DICT_ITEM("device.id", "999999")));
        break;
    case '!': {
        char id[16];
        snprintf(id, sizeof id, "%u", device_id);
        pw_impl_node_update_properties(capture, &SPA_DICT_ITEMS(SPA_DICT_ITEM("device.id", id)));
        break;
    }
    case 't': {
        static unsigned revision;
        char value[32];
        snprintf(value, sizeof value, "Update %u", ++revision);
        if (pw_impl_node_update_properties(
                capture, &SPA_DICT_ITEMS(SPA_DICT_ITEM("node.description", value))) <= 0)
            exit(1);
        break;
    }
    case 'b':
        partner = adapter("browser", "Stream/Output/Audio", false);
        break;
    case 'K': {
        char id[16];
        snprintf(id, sizeof id, "%u", pw_global_get_id(pw_impl_node_get_global(silent_sink)));
        playback_target = id;
        collision = adapter("browser", "Stream/Output/Audio", false);
        playback_target = NULL;
        break;
    }
    case 'U':
        pw_impl_node_destroy(silent_sink);
        temporary = adapter("another_sink", "Audio/Sink", false);
        adapter("null_sink", "Audio/Sink", false);
        break;
    case 'N':
        playback_target = "null_sink";
        collision = adapter("browser", "Stream/Output/Audio", false);
        playback_target = NULL;
        break;
    case 'J':
        playback_target = "discord_sink";
        collision = adapter("browser", "Stream/Output/Audio", false);
        playback_target = NULL;
        break;
    case 'j':
        collision = adapter("browser", "Stream/Output/Audio", false);
        break;
    case 'p':
        partner = adapter("partner", "Audio/Sink", false);
        break;
    case 'P':
        pw_impl_node_destroy(partner);
        partner = NULL;
        break;
    case 'c':
        collision = adapter("games_sink", "Audio/Sink", false);
        break;
    case 'C':
        pw_impl_node_destroy(collision);
        collision = NULL;
        break;
    case '+':
        temporary = adapter("temporary", "Audio/Sink", false);
        break;
    case '=':
        pw_impl_node_update_properties(
            temporary, &SPA_DICT_ITEMS(SPA_DICT_ITEM_INIT("node.description", "Changed in place")));
        break;
    case '-':
        pw_impl_node_destroy(temporary);
        temporary = NULL;
        break;
    default:
        exit(1);
    }
    puts("ok");
    fflush(stdout);
}

int main(int argc, char **argv)
{
#ifdef SHOAL_D5_AUDIT
    if (argc == 2 && !strcmp(argv[1], "--await-restart")) {
        char resume;
        if (read(STDIN_FILENO, &resume, 1) != 1 || resume != '!')
            return 1;
        argc = 1;
        argv[1] = NULL;
    }
#endif
    pw_init(&argc, &argv);
    struct pw_main_loop *loop = pw_main_loop_new(NULL);
    struct pw_loop *l = pw_main_loop_get_loop(loop);
    context = pw_context_new(l, pw_properties_new("config.name", "fixture.conf", NULL), 0);
    if (!context) {
        perror("context");
        return 1;
    }
    struct spa_hook hook;
#ifdef SHOAL_D5_AUDIT
    memset(logbook, 0, sizeof logbook);
#endif
    audit = tmpfile();
    if (!audit)
        return 1;
    pw_context_for_each_global(context, monitor, NULL);
    pw_context_add_listener(context, &hook, &events, NULL);
    pw_loop_add_io(l, STDIN_FILENO, SPA_IO_IN, false, command, NULL);
    pw_main_loop_run(loop);
    return 0;
}
