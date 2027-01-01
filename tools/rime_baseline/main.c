// One timed pass over the benchmark's keystrokes through RIME, with the
// measures of desktop/crates/taigi-desktop-soak/tests/typing_latency.rs: each
// key until its first page of candidates is read, startup to the first key,
// and the processor time and resident memory added by the typing.
//
//   typing_latency deploy FOLDER             compiles the scheme in FOLDER
//   typing_latency type FOLDER < KEYS > OUT  types; FOLDER learns from it
//
// KEYS has a `=GROUP` line before each group and a line per sentence; the end
// of a line is the key that commits it.

#include <rime_api.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <time.h>
#include <unistd.h>

#define SCHEMA "phah_taibun"

static RimeApi* rime;
static RimeSessionId session;

static void fail(const char* what) {
  fprintf(stderr, "rime: %s\n", what);
  exit(1);
}

static double now_us(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1e6 + t.tv_nsec / 1e3;
}

static double cpu_ms(void) {
  struct rusage u;
  getrusage(RUSAGE_SELF, &u);
  return (u.ru_utime.tv_sec + u.ru_stime.tv_sec) * 1e3 + (u.ru_utime.tv_usec + u.ru_stime.tv_usec) / 1e3;
}

static double resident_bytes(void) {
  char command[64];
  snprintf(command, sizeof command, "ps -o rss= -p %d", (int)getpid());
  FILE* ps = popen(command, "r");
  double kilobytes = 0;
  if (!ps || fscanf(ps, "%lf", &kilobytes) != 1) fail("no memory reading");
  pclose(ps);
  return kilobytes * 1024;
}

// The key's time; `listed` counts the keys that show candidates.
static double press(int key, int* listed) {
  double start = now_us();
  rime->process_key(session, key, 0);
  RIME_STRUCT(RimeCommit, commit);
  if (rime->get_commit(session, &commit)) rime->free_commit(&commit);
  RIME_STRUCT(RimeContext, context);
  if (rime->get_context(session, &context)) {
    *listed += context.menu.num_candidates > 0;
    rime->free_context(&context);
  }
  return now_us() - start;
}

static int composing(void) {
  const char* input = rime->get_input(session);
  return input && *input;
}

int main(int argc, char** argv) {
  if (argc != 3) fail("usage: typing_latency deploy|type FOLDER");
  double memory = resident_bytes(), started = now_us();
  rime = rime_get_api();
  RIME_STRUCT(RimeTraits, traits);
  traits.shared_data_dir = traits.user_data_dir = argv[2];
  traits.distribution_name = traits.distribution_code_name = "benchmark";
  traits.distribution_version = "1";
  traits.app_name = "rime.benchmark";
  rime->setup(&traits);
  rime->initialize(&traits);
  if (strcmp(argv[1], "deploy") == 0) {
    if (rime->start_maintenance(True)) rime->join_maintenance_thread();
    session = rime->create_session();
    int built = rime->select_schema(session, SCHEMA), listed = 0;
    if (built) press('a', &listed);
    rime->finalize();
    if (!listed) fail("the scheme did not deploy");
    return 0;
  }
  session = rime->create_session();
  if (!rime->select_schema(session, SCHEMA)) fail("the scheme is not deployed");
  int listed = 0, keys = 0;
  press('a', &listed);
  double startup = now_us() - started;
  rime->clear_composition(session);

  double cpu = cpu_ms();
  char line[4096];
  const char *group = "", *comma = "";
  printf("{\"groups_us\": {");
  while (fgets(line, sizeof line, stdin)) {
    line[strcspn(line, "\n")] = 0;
    if (*line == '=') {
      printf("%s\"%s\": [", group, line + 1);
      group = "], ";
      comma = "";
      continue;
    }
    for (const char* key = line; *key; key++, keys++) {
      printf("%s%.1f", comma, press(*key, &listed));
      comma = ", ";
    }
    printf("%s%.1f", comma, press(' ', &listed));
    comma = ", ";
    keys++;
    // A sentence RIME commits in parts; only the first is a key of the others.
    for (int left = 0; composing(); left++) {
      if (left == 60) fail("a sentence does not commit");
      press(' ', &listed);
    }
  }
  cpu = cpu_ms() - cpu;
  if (listed < keys / 2) fail("too few keys showed candidates");
  printf("]}, \"startup_us\": %.1f, \"cpu_ms\": %.3f, \"memory_bytes\": %.0f}\n", startup, cpu, resident_bytes() - memory);
  rime->destroy_session(session);
  rime->finalize();
  return 0;
}
