// Hiroi's on-device translation as a C ABI: Firefox's translation models run by slimt
// (slimt_c.cpp) and LFM2 run by llama.cpp (llm_c.cpp). Small shims over the two libraries, for
// any caller that isn't Java: the Linux app (rust/crates/hiroi-translation declares these by hand)
// and the Android app's JNI glue for LFM2 (llm_jni.cpp; slimt_jni.cpp does slimt's itself).
//
// Texts are UTF-8 with their lengths (no NUL needed). A function that fails returns NULL or a
// non-zero number and writes why into `error` (`error_size` bytes, NUL-terminated, cut if longer);
// no C++ exception leaves them. Handles are freed by hand and aren't thread-safe: use each from
// one thread at a time.
#ifndef HIROI_TRANSLATION_H
#define HIROI_TRANSLATION_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// ---- slimt -------------------------------------------------------------------------------------

typedef struct hiroi_slimt_service hiroi_slimt_service;
typedef struct hiroi_slimt_model hiroi_slimt_model;

// One worker, no cache (Hiroi keeps translations itself)
hiroi_slimt_service *hiroi_slimt_service_new(char *error, size_t error_size);
void hiroi_slimt_service_free(hiroi_slimt_service *service);

// A model from its files (paths); `target_vocabulary` NULL unless the model has one for each
// language. Its number of layers is read from the model.
hiroi_slimt_model *hiroi_slimt_model_new(const char *model, const char *vocabulary, const char *target_vocabulary,
                                         const char *shortlist, char *error, size_t error_size);
void hiroi_slimt_model_free(hiroi_slimt_model *model);

// Called with each translation, by its text's index
typedef void (*hiroi_slimt_each)(void *user, size_t index, const char *text, size_t length);

// The `count` texts by `model`, and then by `pivot` unless it's NULL (Japanese → English →
// German), in one go; `each` gets every translation before it returns 0.
int hiroi_slimt_translate(hiroi_slimt_service *service, hiroi_slimt_model *model, hiroi_slimt_model *pivot,
                          const char *const *texts, const size_t *lengths, size_t count, hiroi_slimt_each each,
                          void *user, char *error, size_t error_size);

// ---- llama.cpp (LFM2) --------------------------------------------------------------------------

typedef struct hiroi_llm hiroi_llm;

// Once, before the first load: llama.cpp's backends, and its messages silenced. `backends` is
// the folder of ggml's CPU backends where they're libraries of their own (one per processor
// family, the best one loaded), NULL where they're built in.
void hiroi_llm_init(const char *backends);

// The model in the GGUF file at `path`, mapped into memory, run with `threads` threads, with room
// for up to `at_once` texts at once
hiroi_llm *hiroi_llm_load(const char *path, int threads, int at_once, char *error, size_t error_size);

// The model at `offset` in the file `fd` is open on (an APK's asset): mapped where its data is
// aligned as llama.cpp maps it (32 bytes), else read into memory. `fd` stays the caller's.
hiroi_llm *hiroi_llm_load_fd(int fd, int64_t offset, int threads, int at_once, char *error, size_t error_size);

void hiroi_llm_free(hiroi_llm *llm);

// Called with each piece of the answer as it comes (a token's bytes: a character may be split
// between two); a non-zero return stops the answer there
typedef int (*hiroi_llm_piece)(void *user, const char *piece, size_t length);

// The model's answer to `system` (LFM2-ENJP-MT's "Translate to English.") and `text`, greedily,
// at most `max_tokens` tokens, each piece given to `on_piece` as it's made. 0 when it's done
// (or stopped by `on_piece`).
int hiroi_llm_generate(hiroi_llm *llm, const char *system, size_t system_length, const char *text,
                       size_t text_length, int max_tokens, hiroi_llm_piece on_piece, void *user, char *error,
                       size_t error_size);

// As hiroi_llm_piece, for the text at `index`: a non-zero return ends that text's answer there
typedef int (*hiroi_llm_piece_of)(void *user, size_t index, const char *piece, size_t length);

// The text at `index` is done: its answer is all there (`error` NULL), or it has none (why); a
// non-zero return stops them all, those not done yet getting no call
typedef int (*hiroi_llm_end)(void *user, size_t index, const char *error);

// The next text to translate, if there's one now: its bytes and their length (needed only during
// the call), and 1; 0 for none now. With `only_waited`, only one someone waits for. The texts are
// numbered in the order they're given, from 0.
typedef int (*hiroi_llm_next)(void *user, int only_waited, const char **text, size_t *length);

// Whether someone waits for the text at `index` now (non-zero), else it's the background's. Asked
// before every step, so one of the background's may be waited for later.
typedef int (*hiroi_llm_waited)(void *user, size_t index);

// The model's answers to `system` and each text `next` gives, as hiroi_llm_generate's, up to the
// model's `at_once` at a time (each one's translation the same as alone): `next` is asked whenever
// there's room for a text, so one given later joins those being translated. One waited for always has
// room unless as many others are, and while any is, the background's stand still. `waited` NULL: all
// are. A text's pieces go to `on_piece`, then `on_end` says it's done. 0 once `next` has none and
// every text is done (or `on_end` stopped them).
int hiroi_llm_generate_each(hiroi_llm *llm, const char *system, size_t system_length, int max_tokens, hiroi_llm_next next,
                            hiroi_llm_waited waited, hiroi_llm_piece_of on_piece, hiroi_llm_end on_end, void *user,
                            char *error, size_t error_size);

// hiroi_llm_generate_each with the `count` texts, numbered in their order
int hiroi_llm_generate_all(hiroi_llm *llm, const char *system, size_t system_length, const char *const *texts,
                           const size_t *lengths, size_t count, int max_tokens, hiroi_llm_piece_of on_piece,
                           hiroi_llm_end on_end, void *user, char *error, size_t error_size);

#ifdef __cplusplus
}
#endif

#endif
