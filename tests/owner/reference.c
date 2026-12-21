// Independent direct ABI reference. One input block is 15 planar lanes.
// Capture is the observed driver, so its three monitor outputs expose the
// previous published block. All other monitored buses are followers.
#define main original_main
#include "../m4/reference.c"
#undef main
#include <math.h>

enum { N = 1024 };
static float current[15][N], previous[3][N], expected[14][N];
int main(int argc, char **argv) {
  assert(argc == 10);
  load(units, argv[1], "noise_suppressor_mono", 0, 1);
  load(units + 1, argv[2], "ZamCompX2", 0, 3);
  load(units + 2, argv[3], "ldmx_stereo", 4, 5);
  Unit *rn = units, *comp = units + 1, *limit = units + 2;
  rn->ports[2][0] = 80;
  rn->ports[3][0] = 302;
  float params[] = {10, 202.25487f, 3.4f, 2.51421f, -24.59998f, 4.8f, 1, 0, 0};
  for (int i = 0; i < 9; i++)
    comp->ports[i + 5][0] = params[i];
  limit->ports[0][0] = -3.1034484f;
  limit->ports[1][0] = -1.1293436f;
  float line = pow(10., atof(argv[4]) / 20.),
        master = pow(10., atof(argv[5]) / 20.),
        reduce = pow(10., atof(argv[6]) / 20.);
  int first = atoi(argv[7]), rec = atoi(argv[8]), start = atoi(argv[9]);
  for (int i = 0; i < 3; i++)
    if (units[i].d->activate)
      units[i].d->activate(units[i].h);
  for (int block = first;; block++) {
    if (block >= start && !fread(current, sizeof current, 1, stdin))
      break;
    memcpy(rn->ports[0], previous[0], sizeof previous[0]);
    rn->d->run(rn->h, N);
    for (int side = 0; side < 2; side++) {
      for (int j = 0; j < N; j++) {
        float wet = rn->ports[1][j],
              game = current[3 + side][j] + previous[1 + side][j] * line;
        float chat = current[9 + side][j];
        float mix = game;
        for (int c = 5 + side; c < 15; c += 2)
          mix += current[c][j];
        expected[side][j] = expected[side + 2][j] = wet;
        expected[8 + side][j] = mix * master;
        expected[10 + side][j] = chat;
        expected[12 + side][j] = game;
        comp->ports[side][j] = chat + wet * reduce;
      }
    }
    if (block >= rec) {
      comp->d->run(comp->h, N);
      for (int side = 0; side < 2; side++)
        memcpy(limit->ports[4 + side * 2], comp->ports[3 + side],
               sizeof current[0]);
      limit->d->run(limit->h, N);
      for (int i = 0; i < 4; i++)
        memcpy(expected[4 + i], limit->ports[5 + (i % 2) * 2],
               sizeof current[0]);
    }
    if (block >= start)
      assert(fwrite(expected, sizeof expected, 1, stdout) == 1);
    memcpy(previous, current, sizeof previous);
  }
  for (int i = 0; i < 3; i++) {
    if (units[i].d->deactivate)
      units[i].d->deactivate(units[i].h);
    units[i].d->cleanup(units[i].h);
  }
}
