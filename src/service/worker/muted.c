// Private C3 worker. fd 0 is the inherited manager channel, fd 1 the
// already-connected fixture socket at launch only.
#define _GNU_SOURCE
#include <fcntl.h>
#include <pipewire/filter.h>
#include <pipewire/pipewire.h>
#include <signal.h>
#include <stdatomic.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

static struct pw_main_loop *loop;
static struct pw_filter *filter;
static void *ports[2][64];
static unsigned count[2];
static atomic_uint beats;
static atomic_bool fault;
static char nonce[37];
#ifdef SHOAL_QA
static atomic_bool stall;
static void inject(int sig) {
  (void)sig;
  atomic_store(&stall, true);
}
#endif

#ifdef SHOAL_PRIVATE_D5
#include "diagnostic.h"
#else
static void process(void *data, struct spa_io_position *position) {
#ifdef SHOAL_QA
  while (atomic_load(&stall))
    pause(); // test-only blocked audio thread, control loop still responding
#endif
  uint64_t frames = position ? position->clock.duration : 0;
  for (unsigned d = 0; d < 2; d++) {
    for (unsigned i = 0; i < count[d]; i++) {
      void *port = ports[d][i];
      struct pw_buffer *buf = pw_filter_dequeue_buffer(port);
      if (!buf)
        continue;
      if (d) {
        struct spa_buffer *b = buf->buffer;
        struct spa_data *plane = b && b->n_datas == 1 ? b->datas : NULL;
        if (!plane || !plane->chunk || !plane->data) {
          // Never submit uninitialised output. Terminate via control loop.
          atomic_store(&fault, true);
          continue;
        }
        unsigned bytes = 0;
        if (frames && frames <= 2048 &&
            frames <= plane->maxsize / sizeof(float))
          bytes = frames * sizeof(float);
        else
          atomic_store(&fault, true);
        memset(plane->data, 0, bytes);
        *plane->chunk = (struct spa_chunk){.size = bytes,
                                           .stride = sizeof(float),
                                           .flags = SPA_CHUNK_FLAG_EMPTY};
      }
      if (pw_filter_queue_buffer(port, buf) < 0)
        atomic_store(&fault, true);
    }
  }
  atomic_fetch_add(&beats, 1);
}

#endif
static const struct pw_filter_events events = {PW_VERSION_FILTER_EVENTS,
#ifdef SHOAL_PRIVATE_D5
                                               .state_changed = state_changed,
#endif
                                               .process = process};

static void heartbeat(void *data, uint64_t expirations) {
  (void)data;
  (void)expirations;
#ifdef SHOAL_PRIVATE_D5
  unsigned code = atomic_load(&reason);
  if (code)
    _exit(code);
  if (!d5_poll(handles, count[0], count[1]))
    _exit(8);
  atomic_store(&audio, handles->audio);
#endif
  if (atomic_load(&fault) ||
      pw_filter_get_state(filter, NULL) == PW_FILTER_STATE_ERROR)
    _exit(5);
  char reply[64] = {0};
#ifdef SHOAL_QA
  static unsigned ticks;
  if (getenv("SHOAL_STALE") && ++ticks == 4)
    memcpy(nonce, "00000000-1111-4444-8888-000000000000", 36);
#endif
  snprintf(reply, sizeof reply, "%s %u %u", nonce,
           pw_filter_get_node_id(filter), atomic_load(&beats));
  if (send(0, reply, sizeof reply, MSG_DONTWAIT | MSG_NOSIGNAL) != sizeof reply)
    _exit(6);
}
static void stop(void *data, int fd, uint32_t mask) {
  (void)data;
  (void)fd;
  (void)mask;
  pw_main_loop_quit(loop);
}

#ifdef SHOAL_PRIVATE_D5
int d5_worker(int argc, char **argv, void *state) {
#else
int main(int argc, char **argv) {
#endif
  if (argc < 12 || (argc - 6) % 3 || prctl(PR_SET_PDEATHSIG, SIGKILL) ||
      getppid() != atoi(argv[1]) || getppid() == 1)
    return 2;
  const char *dir = getenv("PIPEWIRE_CONFIG_DIR");
  struct sockaddr_un addr = {0};
  socklen_t length = sizeof addr;
  char path[sizeof addr.sun_path];
#ifdef SHOAL_LIVE
  owner = getenv("SHOAL_LIVE_WORKER") != NULL;
  const char *owner_socket = getenv("SHOAL_LIVE_SOCKET");
  if (owner_socket) {
    if (!owner || snprintf(path,sizeof path,"/run/user/%u/pipewire-0",geteuid()) >= (int)sizeof path ||
        strcmp(path,owner_socket)) return 2;
  } else
#endif
  if (!dir || strncmp(dir, "/tmp/shoal-", 11) ||
      snprintf(path, sizeof path, "%s/shoal-m0", dir) >= (int)sizeof path) return 2;
  if (getpeername(1, (struct sockaddr *)&addr, &length) ||
      addr.sun_family != AF_UNIX || length > sizeof addr ||
      strncmp(addr.sun_path, path, sizeof path))
    return 2;
  struct ucred peer;
  socklen_t size = sizeof peer;
  if (getsockopt(1, SOL_SOCKET, SO_PEERCRED, &peer, &size) ||
      peer.pid != atoi(argv[2]) || peer.uid != geteuid() ||
      recv(0, nonce, 36, MSG_WAITALL) != 36)
    return 2;
#ifdef SHOAL_QA
#ifdef SHOAL_LIVE
  if (!owner)
#endif
    signal(SIGUSR1, inject);

  if (getenv("SHOAL_PARTIAL"))
    argc -= 3;
  if (getenv("SHOAL_REORDER") && argc >= 15) {
    for (int i = 6; i < 9; i++) {
      char *tmp = argv[i];
      argv[i] = argv[i + 3];
      argv[i + 3] = tmp;
    }
  }
  if (getenv("SHOAL_EARLY_EXIT"))
    return 7;
#endif
#ifdef SHOAL_PRIVATE_D5
  handles = state;
#ifdef SHOAL_D5_TRACE
  trace_init(dir);
#endif
#endif
  // A plugin can log to stdout even during teardown. Keep those bytes out
  // of the verified PipeWire protocol stream for the worker's whole life.
  int core_fd = fcntl(STDOUT_FILENO, F_DUPFD_CLOEXEC, 3);
  int null_fd = open("/dev/null", O_WRONLY | O_CLOEXEC);
  if (core_fd < 0 || null_fd < 0 || dup2(null_fd, STDOUT_FILENO) < 0)
    return 2;
  close(null_fd);
  pw_init(NULL, NULL);
  loop = pw_main_loop_new(NULL);
  struct pw_loop *l = pw_main_loop_get_loop(loop);
  struct pw_context *context = pw_context_new(l, NULL, 0);
  if (!context)
    return 3;
  struct pw_core *core = pw_context_connect_fd(context, core_fd, NULL, 0);
  if (!core)
    return 3;
  filter = pw_filter_new(
      core, argv[3],
      pw_properties_new("node.name", argv[3], "node.description", argv[4],
                        "media.name", argv[5], "media.class", "Filter",
                        "media.type", "Audio", "media.category", "Filter",
                        "node.want-driver", "true", "node.autoconnect", "false",
                        "node.virtual", "true", NULL));
  if (!filter)
    return 3;
  struct spa_hook listener;
  pw_filter_add_listener(filter, &listener, &events, NULL);
  for (int i = 6; i < argc; i += 3) {
    bool midi = !strncmp(argv[i], "midi-", 5);
    unsigned d = argv[i][midi ? 5 : 0] == 'o';
    if (count[d] >= 64)
      return 4;
    struct pw_properties *props =
        pw_properties_new("format.dsp", midi ? "8 bit raw midi" : "32 bit float mono audio", "port.name",
                          argv[i + 1], NULL);
    if (!midi && *argv[i + 2])
      pw_properties_set(props, "audio.channel", argv[i + 2]);
    void *p =
        pw_filter_add_port(filter, d ? PW_DIRECTION_OUTPUT : PW_DIRECTION_INPUT,
                           PW_FILTER_PORT_FLAG_MAP_BUFFERS, 1, props, NULL, 0);
    if (!p)
      return 4;
    if (midi) {
#ifdef SHOAL_PRIVATE_D5
      if (d) midi_out = p;
      else {
        midi_in = p;
        if (sscanf(argv[i+2],"%d,%d,%d",&listen_channel,&send_channel,&transpose)!=3)
          return 4;
      }
#else
      return 4;
#endif
    } else ports[d][count[d]++] = p;
  }
#ifdef SHOAL_PRIVATE_D5
  // Instruments retain two internal return lanes with no external audio feed.
  if (midi_in && !count[0]) count[0] = 2;
  if (midi_out && !count[1]) count[1] = 2;
#endif
  if (!count[0] || !count[1] ||
      pw_filter_connect(filter, PW_FILTER_FLAG_RT_PROCESS, NULL, 0) < 0)
    return 4;
  struct spa_source *timer = pw_loop_add_timer(l, heartbeat, NULL);
  struct timespec period = {.tv_nsec = 50000000};
  if (!timer || pw_loop_update_timer(l, timer, &period, &period, false) < 0 ||
      !pw_loop_add_io(l, 0, SPA_IO_IN | SPA_IO_HUP | SPA_IO_ERR, false, stop,
                      NULL))
    return 5;
  pw_main_loop_run(loop);
  pw_filter_set_active(filter, false);
  pw_filter_destroy(filter);
  pw_core_disconnect(core);
  pw_context_destroy(context);
  pw_main_loop_destroy(loop);
  pw_deinit();
  return 0;
}
