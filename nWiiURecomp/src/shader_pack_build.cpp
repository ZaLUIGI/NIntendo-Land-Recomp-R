#include "nwiiu/recomp/shader_pack_build.h"

#include "nwiiu/recomp/shader_translate.h"
#include "runtime/latte_program_id.h"
#include "runtime/latte_shader.h"
#include "runtime/latte_shader_pack.h"

#include <atomic>
#include <exception>
#include <optional>
#include <sstream>
#include <thread>
#include <variant>

namespace nwiiu::recomp {
namespace {

using Translated = std::variant<std::monostate, nwii::runtime::LatteVertexStage,
                                nwii::runtime::LattePixelStage>;

Translated translate_one(const RawShader& shader) {
    const auto regs = register_words(shader.regs);
    try {
        if (shader.stage == Stage::Vertex) {
            return nwii::runtime::translate_latte_vertex(regs, shader.program);
        }
        return nwii::runtime::translate_latte_pixel(regs, shader.program);
    } catch (const std::exception&) {
        return std::monostate{};
    }
}

std::vector<Translated> translate_all(const std::vector<const RawShader*>& jobs,
                                      unsigned threads) {
    std::vector<Translated> results(jobs.size());
    std::atomic<size_t> next{0};
    auto work = [&] {
        for (size_t i = next++; i < jobs.size(); i = next++) {
            results[i] = translate_one(*jobs[i]);
        }
    };
    if (threads == 0) {
        threads = std::max(1u, std::thread::hardware_concurrency());
    }
    std::vector<std::thread> pool;
    for (unsigned i = 1; i < threads; ++i) {
        pool.emplace_back(work);
    }
    work();
    for (auto& thread : pool) {
        thread.join();
    }
    return results;
}

}  // namespace

ShaderPackBuild build_shader_pack(const std::vector<RawShader>& shaders,
                                  unsigned threads) {
    std::vector<std::string> ids;
    const auto jobs = distinct_shaders(shaders, ids);
    const auto results = translate_all(jobs, threads);

    ShaderPackBuild build;
    build.distinct = jobs.size();
    nwii::runtime::LatteShaderPackWriter writer;
    for (size_t i = 0; i < jobs.size(); ++i) {
        const RawShader& shader = *jobs[i];
        const auto id = nwii::runtime::latte_program_id(
            static_cast<uint8_t>(shader.stage), shader.regs, shader.program);
        if (const auto* vertex =
                std::get_if<nwii::runtime::LatteVertexStage>(&results[i])) {
            writer.add_vertex(id, *vertex);
        } else if (const auto* pixel =
                       std::get_if<nwii::runtime::LattePixelStage>(&results[i])) {
            writer.add_pixel(id, *pixel);
        } else {
            ++build.failed;
            continue;
        }
        ++build.written;
    }
    build.bytes = writer.serialize();
    return build;
}

std::string shader_pack_summary(const ShaderPackBuild& build) {
    std::ostringstream text;
    text << "distinct=" << build.distinct << " written=" << build.written
         << " failed=" << build.failed << " bytes=" << build.bytes.size()
         << '\n';
    return text.str();
}

}  // namespace nwiiu::recomp
