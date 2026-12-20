// Compiled only into the opt-in diagnostic helper. Keep the verified fd,
// node/port declaration, heartbeat and shutdown path identical to C3.
#define SHOAL_PRIVATE_D5
#define SHOAL_QA
#define main d5_worker
#include "muted.c"
