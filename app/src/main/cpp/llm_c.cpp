// hiroi_translation.h's llama.cpp part: LFM2 run by llama.cpp, one text at a time, as
// llm_jni.cpp runs it for the Android app, behind a C ABI, its answer given piece by piece.

#include <unistd.h>

#include <algorithm>
#include <cstdio>
#include <exception>
#include <mutex>
#include <stdexcept>
#include <string>
#include <vector>

#include "ggml-backend.h"
#include "hiroi_translation.h"
#include "llama.h"

struct hiroi_llm {
  llama_model *model;
  llama_context *context;
};

namespace {

void fail(char *error, size_t size, const char *what) {
  if (error != nullptr && size > 0) std::snprintf(error, size, "%s", what);
}

// llama.cpp's own messages go nowhere: they're for its tools, and would slow it down
void quiet(ggml_log_level, const char *, void *) {}

constexpr int CONTEXT = 2048;

hiroi_llm *start(llama_model *model, int threads, char *error, size_t error_size) {
  if (model == nullptr) {
    fail(error, error_size, "Couldn't load the model");
    return nullptr;
  }
  llama_context_params params = llama_context_default_params();
  params.n_ctx = CONTEXT;
  params.n_batch = CONTEXT;
  params.n_threads = threads;
  params.n_threads_batch = threads;
  llama_context *context = llama_init_from_model(model, params);
  if (context == nullptr) {
    llama_model_free(model);
    fail(error, error_size, "Couldn't start the model");
    return nullptr;
  }
  return new hiroi_llm{model, context};
}

}  // namespace

extern "C" {

void hiroi_llm_init(const char *backends) {
  static std::once_flag once;
  std::call_once(once, [backends] {
    llama_log_set(quiet, nullptr);
    // Backends that are libraries of their own (GGML_BACKEND_DL): the best of the CPU's
    if (backends != nullptr) ggml_backend_load_all_from_path(backends);
    llama_backend_init();
  });
}

hiroi_llm *hiroi_llm_load(const char *path, int threads, char *error, size_t error_size) {
  try {
    llama_model_params params = llama_model_default_params();
    params.load_mode = LLAMA_LOAD_MODE_MMAP;
    return start(llama_model_load_from_file(path, params), threads, error, error_size);
  } catch (const std::exception &e) {
    fail(error, error_size, e.what());
  } catch (...) {
    fail(error, error_size, "Couldn't load the model");
  }
  return nullptr;
}

hiroi_llm *hiroi_llm_load_fd(int fd, int64_t offset, int threads, char *error, size_t error_size) {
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
    return start(model, threads, error, error_size);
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

int hiroi_llm_generate(hiroi_llm *llm, const char *system, size_t system_length, const char *text,
                       size_t text_length, int max_tokens, hiroi_llm_piece on_piece, void *user, char *error,
                       size_t error_size) {
  llama_sampler *sampler = nullptr;
  try {
    const llama_vocab *vocab = llama_model_get_vocab(llm->model);
    std::string system_text(system, system_length);
    std::string user_text(text, text_length);
    llama_chat_message messages[] = {{"system", system_text.c_str()}, {"user", user_text.c_str()}};
    const char *chat_template = llama_model_chat_template(llm->model, nullptr);
    std::vector<char> prompt(2 * (system_text.size() + user_text.size()) + 256);
    int32_t length = llama_chat_apply_template(chat_template, messages, 2, true, prompt.data(), static_cast<int32_t>(prompt.size()));
    if (length > static_cast<int32_t>(prompt.size())) {
      prompt.resize(static_cast<size_t>(length));
      length = llama_chat_apply_template(chat_template, messages, 2, true, prompt.data(), length);
    }
    if (length < 0) throw std::runtime_error("The model has no chat template");

    int32_t count = -llama_tokenize(vocab, prompt.data(), length, nullptr, 0, true, true);
    std::vector<llama_token> tokens(static_cast<size_t>(count));
    if (llama_tokenize(vocab, prompt.data(), length, tokens.data(), count, true, true) < 0) throw std::runtime_error("Couldn't read the text");
    int32_t budget = std::min(max_tokens, CONTEXT - count);
    if (budget <= 0) throw std::runtime_error("The text is too long");

    llama_memory_clear(llama_get_memory(llm->context), true);
    if (llama_decode(llm->context, llama_batch_get_one(tokens.data(), count)) != 0) throw std::runtime_error("Couldn't read the text");

    // Greedily, as Liquid's own settings but without chance: the same text, the same translation
    sampler = llama_sampler_chain_init(llama_sampler_chain_default_params());
    llama_sampler_chain_add(sampler, llama_sampler_init_penalties(llama_vocab_n_tokens(vocab), 64, 1.05F, 0.0F, 0.0F));
    llama_sampler_chain_add(sampler, llama_sampler_init_greedy());
    char piece[256];
    for (int32_t i = 0; i < budget; ++i) {
      llama_token token = llama_sampler_sample(sampler, llm->context, -1);
      if (llama_vocab_is_eog(vocab, token)) break;
      int32_t n = llama_token_to_piece(vocab, token, piece, sizeof(piece), 0, false);
      if (n > 0 && on_piece(user, piece, static_cast<size_t>(n)) != 0) break;
      if (llama_decode(llm->context, llama_batch_get_one(&token, 1)) != 0) throw std::runtime_error("Couldn't translate");
    }
    llama_sampler_free(sampler);
    return 0;
  } catch (const std::exception &e) {
    fail(error, error_size, e.what());
  } catch (...) {
    fail(error, error_size, "Couldn't translate");
  }
  if (sampler != nullptr) llama_sampler_free(sampler);
  return 1;
}

}  // extern "C"
