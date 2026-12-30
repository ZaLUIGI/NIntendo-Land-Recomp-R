/* Written by cbindgen from nl-sound/src; change the Rust and rebuild. */

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include "nl_guest.h"

/**
 * Samples in one frame, left and right in turn.
 */
#define NL_SOUND_FRAME_SAMPLES 288

/**
 * How many of them a second each side has.
 */
#define SOUND_RATE 48000

/**
 * The mixer, shared by the title's calls and the host.
 */
typedef struct NlSound NlSound;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * Must be given back to `nl_sound_free`.
 */
struct NlSound *nl_sound_new(void);

/**
 * # Safety
 * `sound` must come from `nl_sound_new` and not be used again.
 */
void nl_sound_free(struct NlSound *sound);

/**
 * The calls of `snd_core`. They stay usable after `sound` is freed.
 *
 * # Safety
 * `sound` must come from `nl_sound_new`.
 */
NlLibrary *nl_sound_library(const struct NlSound *sound);

/**
 * Starts a frame: queues the title's callbacks for it. Like the functions
 * below, returns false if the title has to stop.
 *
 * # Safety
 * `sound` must come from `nl_sound_new`, and the callbacks of `console` must
 * accept its `context`. The call must be on the thread the title runs on.
 */
bool nl_sound_start_frame(const struct NlSound *sound, const NlConsole *console);

/**
 * Mixes the voices for the final mix callback that gets `data`.
 *
 * # Safety
 * As for `nl_sound_start_frame`.
 */
bool nl_sound_before_callback(const struct NlSound *sound, const NlConsole *console, uint32_t data);

/**
 * Keeps the samples that the final mix callback for `data` has left.
 *
 * # Safety
 * As for `nl_sound_start_frame`.
 */
bool nl_sound_after_callback(const struct NlSound *sound, const NlConsole *console, uint32_t data);

/**
 * Adds the sound frames of one video frame to those that are due.
 *
 * # Safety
 * `sound` must come from `nl_sound_new`.
 */
void nl_sound_video_frame(const struct NlSound *sound);

/**
 * Takes one due sound frame. Returns false if none is.
 *
 * # Safety
 * `sound` must come from `nl_sound_new`.
 */
bool nl_sound_take_due_frame(const struct NlSound *sound);

/**
 * Takes the oldest finished frame. Returns false if there is none.
 *
 * # Safety
 * `sound` must come from `nl_sound_new` and `samples` must have room for
 * `NL_SOUND_FRAME_SAMPLES`.
 */
bool nl_sound_take_frame(const struct NlSound *sound, int16_t *samples);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
