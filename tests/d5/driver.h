// Compiled only for the private D5 oracle. One immutable record per event.
// Neither data-loop callbacks nor link notifications wait for a reader.
#include <time.h>
struct observation {
    atomic_bool ready;
    unsigned id;
    char kind;
    uint64_t ns;
};
static struct observation logbook[65536];
static atomic_uint total;
static void record_event(unsigned id, char kind)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    unsigned j = atomic_fetch_add(&total, 1);
    if (j >= SPA_N_ELEMENTS(logbook))
        return;
    struct observation *e = &logbook[j];
    e->ns = t.tv_sec * 1000000000ull + t.tv_nsec;
    e->id = id;
    e->kind = kind;
    atomic_store(&e->ready, true);
}
static void started(void *data) { record_event(((struct counter *)data)->id, 'S'); }
static void completed(void *data) { record_event(((struct counter *)data)->id, 'C'); }
static void incomplete(void *data) { record_event(((struct counter *)data)->id, 'I'); }

static struct spa_hook link_hooks[128];
static unsigned link_count, link_ids[128];
static void changed(void *data, enum pw_link_state old,
                    enum pw_link_state state, const char *error)
{
    if (state == PW_LINK_STATE_ACTIVE || old == PW_LINK_STATE_ACTIVE)
        record_event(*(unsigned *)data, state == PW_LINK_STATE_ACTIVE ? 'A' : 'P');
}
static const struct pw_impl_link_events link_events = {
    .version = PW_VERSION_IMPL_LINK_EVENTS, .state_changed = changed,
};
static void watch_link(struct pw_global *g)
{
    if (strcmp(pw_global_get_type(g), PW_TYPE_INTERFACE_Link))
        return;
    if (link_count == SPA_N_ELEMENTS(link_hooks))
        exit(1);
    record_event(pw_global_get_id(g), 'L');
    unsigned i = link_count++;
    link_ids[i] = pw_global_get_id(g);
    pw_impl_link_add_listener(pw_global_get_object(g), &link_hooks[i],
                              &link_events, &link_ids[i]);
}
static void observations(void)
{
    unsigned limit = atomic_load(&total);
    if (limit > SPA_N_ELEMENTS(logbook))
        puts("! 0 overflow");
    for (unsigned j = 0; j < SPA_MIN(limit, SPA_N_ELEMENTS(logbook)); j++) {
        struct observation *e = &logbook[j];
        if (!atomic_load(&e->ready))
            break;
        printf("%c %u %llu\n", e->kind, e->id, (unsigned long long)e->ns);
    }
}
