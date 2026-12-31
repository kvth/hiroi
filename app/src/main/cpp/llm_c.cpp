// hiroi_translation.h's llama.cpp part: LFM2 run by llama.cpp behind a C ABI, for the Linux app
// and, through llm_jni.cpp, the Android app. Several texts are translated at once, one
// sequence each, every step one token for each of them in one batch: the model's weights are read
// once a step for all of them, which is most of what a step costs on a CPU. The start of the
// prompt, the same for every text with the same system prompt, is read once and kept (the
// sequence's state after it, restored for each text). Greedily, and each sequence with a memory of
// its own as large as the one text had before: a text's tokens lie in it as they did then, so it's
// worked out in the same order and translated exactly as before, alone or beside others (with one
// memory for all, a word in about one translation in 60 came out differently, a rounding apart).
// While someone waits for a text, only those waited for go on: the others stand still where they
// are, or, where their sequence is needed, are put aside with its state and go on from it later.

#include <unistd.h>

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <exception>
#include <list>
#include <map>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <string>
#include <vector>

#include "ggml-backend.h"
#include "hiroi_translation.h"
#include "llama.h"

namespace {

// At most this many tokens per text, its prompt and its translation, as when it was one at a time
constexpr int CONTEXT = 2048;

// The prompt's start for a system prompt, read: its tokens and the sequence's state after them
struct Prefix {
  std::vector<llama_token> tokens;
  std::vector<uint8_t> state;
};

}  // namespace

struct hiroi_llm {
  llama_model *model;
  llama_context *context;
  // Texts translated at once
  int at_once;
  // By system prompt ("Translate to English.", "Translate to Japanese.")
  std::map<std::string, Prefix> prefixes;
};

namespace {

void fail(char *error, size_t size, const char *what) {
  if (error != nullptr && size > 0) std::snprintf(error, size, "%s", what);
}

// llama.cpp's own messages go nowhere: they're for its tools, and would slow it down
void quiet(ggml_log_level, const char *, void *) {}

hiroi_llm *start(llama_model *model, int threads, int at_once, char *error, size_t error_size) {
  if (model == nullptr) {
    fail(error, error_size, "Couldn't load the model");
    return nullptr;
  }
  llama_context_params params = llama_context_default_params();
  // CONTEXT tokens for each sequence, in a memory of its own
  params.n_ctx = static_cast<uint32_t>(at_once * CONTEXT);
  params.n_batch = CONTEXT;
  params.n_seq_max = static_cast<uint32_t>(at_once);
  params.kv_unified = false;
  params.n_threads = threads;
  params.n_threads_batch = threads;
  llama_context *context = llama_init_from_model(model, params);
  if (context == nullptr) {
    llama_model_free(model);
    fail(error, error_size, "Couldn't start the model");
    return nullptr;
  }
  return new hiroi_llm{model, context, at_once, {}};
}

std::string render(const llama_model *model, const std::string &system, const std::string &text) {
  llama_chat_message messages[] = {{"system", system.c_str()}, {"user", text.c_str()}};
  const char *chat_template = llama_model_chat_template(model, nullptr);
  std::vector<char> prompt(2 * (system.size() + text.size()) + 256);
  int32_t length = llama_chat_apply_template(chat_template, messages, 2, true, prompt.data(), static_cast<int32_t>(prompt.size()));
  if (length > static_cast<int32_t>(prompt.size())) {
    prompt.resize(static_cast<size_t>(length));
    length = llama_chat_apply_template(chat_template, messages, 2, true, prompt.data(), length);
  }
  if (length < 0) throw std::runtime_error("The model has no chat template");
  return {prompt.data(), static_cast<size_t>(length)};
}

std::vector<llama_token> tokenize(const llama_vocab *vocab, const std::string &text) {
  int32_t count = -llama_tokenize(vocab, text.data(), static_cast<int32_t>(text.size()), nullptr, 0, true, true);
  std::vector<llama_token> tokens(static_cast<size_t>(std::max(count, 0)));
  if (llama_tokenize(vocab, text.data(), static_cast<int32_t>(text.size()), tokens.data(), count, true, true) < 0) {
    throw std::runtime_error("Couldn't read the text");
  }
  return tokens;
}

struct BatchFree {
  void operator()(llama_batch_ext *batch) const { llama_batch_ext_free(batch); }
};
struct SamplerFree {
  void operator()(llama_sampler *sampler) const { llama_sampler_free(sampler); }
};

// Greedily, as Liquid's own settings but without chance: the same text, the same translation
llama_sampler *sampler_of(const llama_vocab *vocab) {
  llama_sampler *sampler = llama_sampler_chain_init(llama_sampler_chain_default_params());
  llama_sampler_chain_add(sampler, llama_sampler_init_penalties(llama_vocab_n_tokens(vocab), 64, 1.05F, 0.0F, 0.0F));
  llama_sampler_chain_add(sampler, llama_sampler_init_greedy());
  return sampler;
}

// A text being translated, in the sequence of its place in Run's slots
struct Slot {
  bool busy = false;
  // Someone waits for it (else it's the background's)
  bool waited = false;
  size_t index = 0;
  llama_pos pos = 0;
  int budget = 0;
  int made = 0;
  llama_token last = 0;
  int32_t output = -1;
  std::unique_ptr<llama_sampler, SamplerFree> sampler;
};

// A text put aside for ones waited for: as it was, and its sequence's state
struct Parked {
  Slot slot;
  std::vector<uint8_t> state;
};

// One hiroi_llm_generate_each
class Run {
 public:
  Run(hiroi_llm *llm, const std::string &system, int max_tokens, hiroi_llm_next next, hiroi_llm_waited waited, hiroi_llm_piece_of on_piece, hiroi_llm_end on_end, void *user)
      : llm_(llm),
        context_(llm->context),
        memory_(llama_get_memory(llm->context)),
        vocab_(llama_model_get_vocab(llm->model)),
        system_(system),
        max_tokens_(max_tokens),
        next_(next),
        waited_(waited),
        on_piece_(on_piece),
        on_end_(on_end),
        user_(user),
        batch_(llama_batch_ext_init(llm->context)),
        slots_(static_cast<size_t>(llm->at_once)) {}

  void each() {
    llama_memory_clear(memory_, true);
    for (;;) {
      bool waited = fill();
      if (stopped_) return;
      // A step: the token each text has just got, all in one batch; only those waited for, if any is
      llama_batch_ext_clear(batch_.get());
      int added = 0;
      for (llama_seq_id seq = 0; seq < count(); ++seq) {
        Slot &slot = at(seq);
        slot.output = -1;
        if (!slot.busy || (waited && !slot.waited)) continue;
        slot.output = add(seq, slot.last, slot.pos++, true);
        ++added;
      }
      // None busy, and there were none to take: done
      if (added == 0) return;
      if (llama_process(context_, LLAMA_PROCESS_TYPE_DECODE, batch_.get()) != 0) throw std::runtime_error("Couldn't translate");
      for (llama_seq_id seq = 0; seq < count(); ++seq) {
        Slot &slot = at(seq);
        if (slot.output < 0) continue;
        take(seq, llama_sampler_sample(slot.sampler.get(), context_, slot.output));
        if (stopped_) return;
      }
    }
  }

 private:
  llama_seq_id count() const { return static_cast<llama_seq_id>(slots_.size()); }
  Slot &at(llama_seq_id seq) { return slots_[static_cast<size_t>(seq)]; }

  // Texts into the sequences: those waited for first, the background's put aside for them where
  // there's no room; the background's only while none is waited for. Whether one is.
  bool fill() {
    // One of the background's may be waited for since
    for (Slot &slot : slots_) slot.waited = slot.busy && is_waited(slot.index);
    for (Parked &parked : parked_) parked.slot.waited = is_waited(parked.slot.index);
    for (auto it = parked_.begin(); it != parked_.end();) {
      if (it->slot.waited && has_room()) {
        resume(room(), *it);
        it = parked_.erase(it);
      } else {
        ++it;
      }
    }
    while (!stopped_ && has_room() && begin_next(true)) {
    }
    while (!stopped_ && !any_waited()) {
      if (free_sequence() < 0) return false;
      if (!parked_.empty()) {
        resume(free_sequence(), parked_.front());
        parked_.pop_front();
      } else if (!begin_next(false)) {
        return false;
      }
    }
    return true;
  }

  bool is_waited(size_t index) { return waited_ == nullptr || waited_(user_, index) != 0; }

  bool any_waited() const {
    return std::any_of(slots_.begin(), slots_.end(), [](const Slot &it) { return it.busy && it.waited; });
  }

  // Whether a text waited for can have a sequence: one that's free or the background's
  bool has_room() const {
    return std::any_of(slots_.begin(), slots_.end(), [](const Slot &it) { return !it.busy || !it.waited; });
  }

  llama_seq_id free_sequence() const {
    auto it = std::find_if(slots_.begin(), slots_.end(), [](const Slot &slot) { return !slot.busy; });
    return it == slots_.end() ? -1 : static_cast<llama_seq_id>(it - slots_.begin());
  }

  // A free sequence, one of the background's texts put aside if there's none (has_room)
  llama_seq_id room() {
    llama_seq_id seq = free_sequence();
    if (seq >= 0) return seq;
    seq = 0;
    while (at(seq).waited) ++seq;
    Parked parked;
    parked.state.resize(llama_state_seq_get_size(context_, seq));
    if (llama_state_seq_get_data(context_, parked.state.data(), parked.state.size(), seq) != parked.state.size()) {
      throw std::runtime_error("Couldn't put a text aside");
    }
    parked.slot = std::move(at(seq));
    parked_.push_back(std::move(parked));
    at(seq) = Slot{};
    return seq;
  }

  void resume(llama_seq_id seq, Parked &parked) {
    llama_memory_seq_rm(memory_, seq, -1, -1);
    if (llama_state_seq_set_data(context_, parked.state.data(), parked.state.size(), seq) == 0) {
      throw std::runtime_error("Couldn't go on with a text");
    }
    at(seq) = std::move(parked.slot);
  }

  // The next text, if there's one (only one waited for: `only_waited`), into a sequence, its
  // prompt read and its first token taken; false if there's none now
  bool begin_next(bool only_waited) {
    const char *given = nullptr;
    size_t given_length = 0;
    if (next_(user_, only_waited ? 1 : 0, &given, &given_length) == 0) return false;
    std::string text(given, given_length);
    size_t index = taken_++;
    std::vector<llama_token> tokens = tokenize(vocab_, render(llm_->model, system_, text));
    int budget = std::min(max_tokens_, CONTEXT - static_cast<int>(tokens.size()));
    if (budget <= 0) {
      if (on_end_(user_, index, "The text is too long") != 0) stopped_ = true;
      return true;
    }
    llama_seq_id seq = room();
    Slot &slot = at(seq);
    slot.busy = true;
    slot.waited = is_waited(index);
    slot.index = index;
    slot.budget = budget;
    slot.made = 0;
    slot.sampler.reset(sampler_of(vocab_));
    read(seq, tokens);
    take(seq, llama_sampler_sample(slot.sampler.get(), context_, -1));
    return true;
  }

  int32_t add(llama_seq_id seq, llama_token token, llama_pos pos, bool output) {
    int32_t i = llama_batch_ext_add_token(batch_.get(), seq, token);
    if (i < 0) throw std::runtime_error("Couldn't read the text");
    llama_batch_ext_set_pos(batch_.get(), i, &pos);
    llama_batch_ext_set_output_logits(batch_.get(), i, output);
    return i;
  }

  // `count` tokens into `seq` from position `from`, the logits for the last one kept
  void decode(llama_seq_id seq, const llama_token *tokens, size_t count, llama_pos from) {
    llama_batch_ext_clear(batch_.get());
    for (size_t i = 0; i < count; ++i) add(seq, tokens[i], from + static_cast<llama_pos>(i), i + 1 == count);
    if (llama_process(context_, LLAMA_PROCESS_TYPE_DECODE, batch_.get()) != 0) throw std::runtime_error("Couldn't read the text");
  }

  // The prompt into `seq`: from the start kept for the system prompt where it begins with it, else
  // the start read and kept first (what the prompt without a text has in common with this one, but
  // never all of it: the last token gives the logits)
  void read(llama_seq_id seq, const std::vector<llama_token> &tokens) {
    llama_memory_seq_rm(memory_, seq, -1, -1);
    size_t from = 0;
    auto kept = llm_->prefixes.find(system_);
    if (kept == llm_->prefixes.end()) {
      std::vector<llama_token> empty = tokenize(vocab_, render(llm_->model, system_, ""));
      size_t common = 0;
      while (common < empty.size() && common + 1 < tokens.size() && empty[common] == tokens[common]) ++common;
      if (common > 0) {
        decode(seq, tokens.data(), common, 0);
        Prefix prefix{{tokens.begin(), tokens.begin() + static_cast<std::ptrdiff_t>(common)}, {}};
        prefix.state.resize(llama_state_seq_get_size(context_, seq));
        if (llama_state_seq_get_data(context_, prefix.state.data(), prefix.state.size(), seq) == prefix.state.size()) {
          llm_->prefixes.emplace(system_, std::move(prefix));
        }
        from = common;
      }
    } else {
      const Prefix &prefix = kept->second;
      if (prefix.tokens.size() < tokens.size() && std::equal(prefix.tokens.begin(), prefix.tokens.end(), tokens.begin()) &&
          llama_state_seq_set_data(context_, prefix.state.data(), prefix.state.size(), seq) != 0) {
        from = prefix.tokens.size();
      } else {
        llama_memory_seq_rm(memory_, seq, -1, -1);
      }
    }
    decode(seq, tokens.data() + from, tokens.size() - from, static_cast<llama_pos>(from));
    at(seq).pos = static_cast<llama_pos>(tokens.size());
  }

  // `token` for the text in `seq`: given on, else its answer's end, and its sequence free again
  // (stopped_ set if on_end stops them all)
  void take(llama_seq_id seq, llama_token token) {
    Slot &slot = at(seq);
    bool done = llama_vocab_is_eog(vocab_, token);
    if (!done) {
      char piece[256];
      int32_t n = llama_token_to_piece(vocab_, token, piece, sizeof(piece), 0, false);
      if (n > 0 && on_piece_(user_, slot.index, piece, static_cast<size_t>(n)) != 0) done = true;
      if (++slot.made >= slot.budget) done = true;
    }
    if (!done) {
      slot.last = token;
      return;
    }
    slot.busy = false;
    slot.sampler.reset();
    llama_memory_seq_rm(memory_, seq, -1, -1);
    if (on_end_(user_, slot.index, nullptr) != 0) stopped_ = true;
  }

  hiroi_llm *llm_;
  llama_context *context_;
  llama_memory_t memory_;
  const llama_vocab *vocab_;
  const std::string &system_;
  int max_tokens_;
  hiroi_llm_next next_;
  hiroi_llm_waited waited_;
  hiroi_llm_piece_of on_piece_;
  hiroi_llm_end on_end_;
  void *user_;
  std::unique_ptr<llama_batch_ext, BatchFree> batch_;
  std::vector<Slot> slots_;
  std::list<Parked> parked_;
  // Texts taken so far
  size_t taken_ = 0;
  bool stopped_ = false;
};

// hiroi_llm_generate_all's texts, through hiroi_llm_generate_each
struct All {
  const char *const *texts;
  const size_t *lengths;
  size_t count;
  size_t next;
  hiroi_llm_piece_of on_piece;
  hiroi_llm_end on_end;
  void *user;
};

int all_next(void *user, int, const char **text, size_t *length) {
  auto *all = static_cast<All *>(user);
  if (all->next >= all->count) return 0;
  *text = all->texts[all->next];
  *length = all->lengths[all->next];
  ++all->next;
  return 1;
}

int all_piece(void *user, size_t index, const char *piece, size_t length) {
  auto *all = static_cast<All *>(user);
  return all->on_piece(all->user, index, piece, length);
}

int all_end(void *user, size_t index, const char *error) {
  auto *all = static_cast<All *>(user);
  return all->on_end(all->user, index, error);
}

// hiroi_llm_generate's text alone, through hiroi_llm_generate_all
struct One {
  hiroi_llm_piece on_piece;
  void *user;
  std::string error;
};

int one_piece(void *user, size_t, const char *piece, size_t length) {
  auto *one = static_cast<One *>(user);
  return one->on_piece(one->user, piece, length);
}

int one_end(void *user, size_t, const char *error) {
  if (error != nullptr) static_cast<One *>(user)->error = error;
  return 0;
}

}  // namespace

extern "C" {

void hiroi_llm_init(const char *backends) {
  static std::once_flag once;
  std::call_once(once, [backends] {
    llama_log_set(quiet, nullptr);
    // Backends that are libraries of their own (GGML_BACKEND_DL): the best of the CPU's
    if (backends != nullptr) ggml_backend_load_all_from_path(backends);
#ifdef HIROI_GGML_ANDROID_VARIANTS
    // In the APK, found by name: the first of these the processor runs (each says whether it can
    // as it's loaded), the one with 8-bit integer matrix multiplication (i8mm) first
    for (const char *name : {"libggml-cpu-android_armv8.6_1.so", "libggml-cpu-android_armv8.2_2.so"}) {
      if (ggml_backend_load(name) != nullptr) break;
    }
#endif
    llama_backend_init();
  });
}

hiroi_llm *hiroi_llm_load(const char *path, int threads, int at_once, char *error, size_t error_size) {
  try {
    llama_model_params params = llama_model_default_params();
    params.load_mode = LLAMA_LOAD_MODE_MMAP;
    return start(llama_model_load_from_file(path, params), threads, at_once, error, error_size);
  } catch (const std::exception &e) {
    fail(error, error_size, e.what());
  } catch (...) {
    fail(error, error_size, "Couldn't load the model");
  }
  return nullptr;
}

hiroi_llm *hiroi_llm_load_fd(int fd, int64_t offset, int threads, int at_once, char *error, size_t error_size) {
  try {
    FILE *file = fdopen(dup(fd), "rb");
    if (file == nullptr || fseeko(file, static_cast<off_t>(offset), SEEK_SET) != 0) {
      if (file != nullptr) fclose(file);
      fail(error, error_size, "Couldn't open the model");
      return nullptr;
    }
    llama_model_params params = llama_model_default_params();
    params.load_mode = offset % 32 == 0 ? LLAMA_LOAD_MODE_MMAP : LLAMA_LOAD_MODE_NONE;
    llama_model *model = llama_model_load_from_file_ptr(file, params);
    // The model keeps its memory mapped, or what it read: the file isn't needed any more
    fclose(file);
    return start(model, threads, at_once, error, error_size);
  } catch (const std::exception &e) {
    fail(error, error_size, e.what());
  } catch (...) {
    fail(error, error_size, "Couldn't load the model");
  }
  return nullptr;
}

void hiroi_llm_free(hiroi_llm *llm) {
  if (llm == nullptr) return;
  llama_free(llm->context);
  llama_model_free(llm->model);
  delete llm;
}

int hiroi_llm_generate_each(hiroi_llm *llm, const char *system, size_t system_length, int max_tokens, hiroi_llm_next next,
                            hiroi_llm_waited waited, hiroi_llm_piece_of on_piece, hiroi_llm_end on_end, void *user, char *error, size_t error_size) {
  try {
    std::string system_text(system, system_length);
    Run(llm, system_text, max_tokens, next, waited, on_piece, on_end, user).each();
    return 0;
  } catch (const std::exception &e) {
    fail(error, error_size, e.what());
  } catch (...) {
    fail(error, error_size, "Couldn't translate");
  }
  return 1;
}

int hiroi_llm_generate_all(hiroi_llm *llm, const char *system, size_t system_length, const char *const *texts,
                           const size_t *lengths, size_t count, int max_tokens, hiroi_llm_piece_of on_piece,
                           hiroi_llm_end on_end, void *user, char *error, size_t error_size) {
  All all{texts, lengths, count, 0, on_piece, on_end, user};
  return hiroi_llm_generate_each(llm, system, system_length, max_tokens, all_next, nullptr, all_piece, all_end, &all, error, error_size);
}

int hiroi_llm_generate(hiroi_llm *llm, const char *system, size_t system_length, const char *text,
                       size_t text_length, int max_tokens, hiroi_llm_piece on_piece, void *user, char *error,
                       size_t error_size) {
  One one{on_piece, user, {}};
  if (hiroi_llm_generate_all(llm, system, system_length, &text, &text_length, 1, max_tokens, one_piece, one_end, &one,
                             error, error_size) != 0) {
    return 1;
  }
  if (!one.error.empty()) {
    fail(error, error_size, one.error.c_str());
    return 1;
  }
  return 0;
}

}  // extern "C"
