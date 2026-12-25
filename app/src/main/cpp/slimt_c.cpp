// hiroi_translation.h's slimt part: Firefox's translation models run by slimt, as slimt_jni.cpp
// runs them for the Android app, behind a C ABI.

#include <cstdio>
#include <cstring>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include "hiroi_translation.h"
#include "slimt/Io.hh"
#include "slimt/slimt.hh"

struct hiroi_slimt_service {
  explicit hiroi_slimt_service(const slimt::Config &config) : blocking(config) {}
  slimt::Blocking blocking;
};

struct hiroi_slimt_model {
  std::shared_ptr<slimt::Model> model;
};

namespace {

void fail(char *error, size_t size, const char *what) {
  if (error != nullptr && size > 0) std::snprintf(error, size, "%s", what);
}

// Firefox's models differ in their number of layers (its "base" ones have more than the tiny
// ones slimt was made for): counted from the names of the model's parameters, encoder_l6_…
void count_layers(const std::string &path, size_t &encoder, size_t &decoder) {
  slimt::io::MmapFile file(path);
  for (const auto &item : slimt::io::load_items(file.data())) {
    auto count = [&](const char *prefix, size_t &out) {
      size_t length = std::strlen(prefix);
      if (item.name.compare(0, length, prefix) != 0) return;
      size_t layer = 0;
      size_t i = length;
      while (i < item.name.size() && item.name[i] >= '0' && item.name[i] <= '9') {
        layer = layer * 10 + static_cast<size_t>(item.name[i] - '0');
        ++i;
      }
      if (i > length && layer > out) out = layer;
    };
    count("encoder_l", encoder);
    count("decoder_l", decoder);
  }
}

}  // namespace

extern "C" {

hiroi_slimt_service *hiroi_slimt_service_new(char *error, size_t error_size) {
  try {
    slimt::Config config;
    config.workers = 1;
    config.cache_size = 0;  // Hiroi keeps translations itself
    return new hiroi_slimt_service(config);
  } catch (const std::exception &e) {
    fail(error, error_size, e.what());
  } catch (...) {
    fail(error, error_size, "slimt failed");
  }
  return nullptr;
}

void hiroi_slimt_service_free(hiroi_slimt_service *service) { delete service; }

hiroi_slimt_model *hiroi_slimt_model_new(const char *model, const char *vocabulary, const char *target_vocabulary,
                                         const char *shortlist, char *error, size_t error_size) {
  try {
    slimt::Package<std::string> package{
        .model = model,
        .vocabulary = vocabulary,
        .target_vocabulary = target_vocabulary != nullptr ? std::string(target_vocabulary) : std::string(),
        .shortlist = shortlist,
        .ssplit = std::string(),
    };
    slimt::Model::Config config = slimt::preset::tiny();
    size_t encoder = 0;
    size_t decoder = 0;
    count_layers(package.model, encoder, decoder);
    if (encoder > 0) config.encoder_layers = encoder;
    if (decoder > 0) config.decoder_layers = decoder;
    return new hiroi_slimt_model{std::make_shared<slimt::Model>(config, package)};
  } catch (const std::exception &e) {
    fail(error, error_size, e.what());
  } catch (...) {
    fail(error, error_size, "slimt couldn't load the model");
  }
  return nullptr;
}

void hiroi_slimt_model_free(hiroi_slimt_model *model) { delete model; }

int hiroi_slimt_translate(hiroi_slimt_service *service, hiroi_slimt_model *model, hiroi_slimt_model *pivot,
                          const char *const *texts, const size_t *lengths, size_t count, hiroi_slimt_each each,
                          void *user, char *error, size_t error_size) {
  try {
    std::vector<std::string> sources;
    sources.reserve(count);
    for (size_t i = 0; i < count; ++i) sources.emplace_back(texts[i], lengths[i]);
    slimt::Options options;
    std::vector<slimt::Response> responses =
        pivot == nullptr ? service->blocking.translate(model->model, std::move(sources), options)
                         : service->blocking.pivot(model->model, pivot->model, std::move(sources), options);
    for (size_t i = 0; i < responses.size(); ++i) {
      const std::string &text = responses[i].target.text;
      each(user, i, text.data(), text.size());
    }
    return 0;
  } catch (const std::exception &e) {
    fail(error, error_size, e.what());
  } catch (...) {
    fail(error, error_size, "slimt couldn't translate");
  }
  return 1;
}

}  // extern "C"
