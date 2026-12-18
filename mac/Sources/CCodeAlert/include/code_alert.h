// The Rust core's C interface. See app/src/ffi.rs; text goes both ways as JSON.
#ifndef CODE_ALERT_H
#define CODE_ALERT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef void (*ca_wake_fn)(void);

/// Starts the engine. Returns "{}" or {"error": "..."}; free it with ca_free.
char *ca_start(const char *config, ca_wake_fn wake);
/// Takes in what happened and returns what should be on screen; free it with ca_free.
char *ca_update(const char *input);
/// Opens or closes the panel outright, for pictures of it.
void ca_force_open(bool open);
/// Stops listening and removes the socket.
void ca_stop(void);
void ca_free(char *text);
/// The version, as text that must not be freed.
const char *ca_version(void);

/// Numbers written per piece by ca_wave: x, y, width, height, turn in degrees, red, green, blue, opacity, glow.
#define CA_WAVE_PART 10
/// The pieces of a creature at clock time t. Returns how many were written (at most cap).
size_t ca_wave(uint8_t phase, float since, bool long_finish, bool unread, bool perk, double t,
               const float *kids, size_t kid_count, float *out, size_t cap);

#endif
