#include "nwiiu/recomp/shader_translate.h"

#include "nwiiu/recomp/shader_identity.h"
#include "runtime/latte_shader.h"

#include <algorithm>
#include <atomic>
#include <exception>
#include <set>
#include <utility>
#include <sstream>
#include <thread>

namespace nwiiu::recomp {
namespace {

constexpr size_t kVsOutIdCount = 3;
constexpr size_t kVsOutIdFirst = 4;
constexpr size_t kVsOutIdWords = 10;
constexpr size_t kPsControl = 2;
constexpr uint32_t kPsInterpolantMask = 0x3F;
constexpr size_t kPsInputFirst = 5;
constexpr size_t kPsInputMax = 32;
constexpr uint32_t kSemanticLimit = 32;
constexpr uint32_t kUnusedSemantic = 0xFF;

struct Outcome {
    bool translated{};
    std::string reason;
    uint32_t highest_semantic{};
    bool semantic_out_of_range{};
    bool unused_semantic{};
    size_t samplers{};
    size_t plain_samplers{};
    size_t depth_compare_samplers{};
    size_t cube_samplers{};
    size_t layered_samplers{};
    size_t blocks{};
    bool computed_block_index{};
    size_t color_outputs{};
    size_t input_slots{};
};

void count_samplers(Outcome& outcome,
                    const std::vector<nwii::runtime::LatteSamplerEntry>& list) {
    using nwii::runtime::LatteSamplerKind;
    outcome.samplers = list.size();
    for (const auto& entry : list) {
        switch (entry.kind) {
        case LatteSamplerKind::Plain2D:
            ++outcome.plain_samplers;
            break;
        case LatteSamplerKind::DepthCompare2D:
            ++outcome.depth_compare_samplers;
            break;
        case LatteSamplerKind::Cube:
        case LatteSamplerKind::CubeArray:
            ++outcome.cube_samplers;
            break;
        case LatteSamplerKind::Volume:
        case LatteSamplerKind::Array2D:
            ++outcome.layered_samplers;
            break;
        }
    }
}

uint32_t word_at(const std::vector<uint32_t>& regs, size_t index) {
    return index < regs.size() ? regs[index] : 0;
}

std::vector<uint32_t> declared_semantics(Stage stage,
                                         const std::vector<uint32_t>& regs) {
    std::vector<uint32_t> semantics;
    if (stage == Stage::Vertex) {
        const size_t words =
            std::min<size_t>(word_at(regs, kVsOutIdCount), kVsOutIdWords);
        for (size_t i = 0; i < words * 4; ++i) {
            semantics.push_back(
                (word_at(regs, kVsOutIdFirst + i / 4) >> (8 * (i % 4))) &
                0xFFu);
        }
    } else {
        const size_t count = std::min<size_t>(
            word_at(regs, kPsControl) & kPsInterpolantMask, kPsInputMax);
        for (size_t i = 0; i < count; ++i) {
            semantics.push_back(word_at(regs, kPsInputFirst + i) & 0xFFu);
        }
    }
    return semantics;
}

std::string failure_reason(const std::exception& error) {
    if (const auto* known =
            dynamic_cast<const nwii::runtime::LatteShaderError*>(&error)) {
        return known->reason();
    }
    return std::string{"unexpected error: "} + error.what();
}

Outcome translate_one(const RawShader& shader) {
    Outcome outcome;
    const auto regs = register_words(shader.regs);
    for (const uint32_t semantic : declared_semantics(shader.stage, regs)) {
        if (semantic == kUnusedSemantic) {
            outcome.unused_semantic = true;
            continue;
        }
        outcome.highest_semantic =
            std::max(outcome.highest_semantic, semantic);
        outcome.semantic_out_of_range |= semantic >= kSemanticLimit;
    }
    try {
        if (shader.stage == Stage::Vertex) {
            const auto stage =
                nwii::runtime::translate_latte_vertex(regs, shader.program);
            count_samplers(outcome, stage.samplers);
            outcome.blocks = stage.uniform_blocks.size();
            outcome.computed_block_index = stage.computed_block_index;
            outcome.input_slots = stage.input_slots.size();
        } else {
            const auto stage =
                nwii::runtime::translate_latte_pixel(regs, shader.program);
            count_samplers(outcome, stage.samplers);
            outcome.blocks = stage.uniform_blocks.size();
            outcome.computed_block_index = stage.computed_block_index;
            outcome.color_outputs = stage.color_outputs.size();
        }
        outcome.translated = true;
    } catch (const std::exception& error) {
        outcome.reason = failure_reason(error);
    }
    return outcome;
}

std::vector<Outcome> translate_all(const std::vector<const RawShader*>& jobs,
                                   unsigned threads) {
    std::vector<Outcome> outcomes(jobs.size());
    std::atomic<size_t> next{0};
    auto work = [&] {
        for (size_t i = next++; i < jobs.size(); i = next++) {
            outcomes[i] = translate_one(*jobs[i]);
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
    return outcomes;
}

}  // namespace

std::vector<uint32_t> register_words(const std::vector<uint8_t>& regs) {
    std::vector<uint32_t> words;
    for (size_t offset = 0; offset + 4 <= regs.size(); offset += 4) {
        words.push_back(rd_be32(regs, offset));
    }
    return words;
}

std::vector<const RawShader*>
distinct_shaders(const std::vector<RawShader>& shaders,
                 std::vector<std::string>& ids) {
    std::vector<const RawShader*> jobs;
    std::set<std::string> seen;
    for (const auto& shader : shaders) {
        if (shader.stage != Stage::Vertex && shader.stage != Stage::Pixel) {
            continue;
        }
        std::string id =
            compute_program_id(shader.stage, shader.regs, shader.program)
                .hex();
        if (seen.insert(id).second) {
            jobs.push_back(&shader);
            ids.push_back(std::move(id));
        }
    }
    return jobs;
}

namespace {

void add_to_group(std::vector<FailureGroup>& groups, const std::string& reason,
                  Stage stage, const std::string& id) {
    auto found = std::find_if(groups.begin(), groups.end(),
                              [&](const FailureGroup& group) {
                                  return group.reason == reason;
                              });
    if (found == groups.end()) {
        groups.push_back({reason, 0, 0, 0, {}});
        found = groups.end() - 1;
    }
    ++found->count;
    ++(stage == Stage::Vertex ? found->vertex_count : found->pixel_count);
    if (found->examples.size() < 3) {
        found->examples.push_back(id);
    }
}

}  // namespace

TranslateCoverage translate_corpus(const std::vector<RawShader>& shaders,
                                   unsigned threads) {
    std::vector<std::string> ids;
    const auto jobs = distinct_shaders(shaders, ids);
    const auto outcomes = translate_all(jobs, threads);

    TranslateCoverage coverage;
    for (size_t i = 0; i < jobs.size(); ++i) {
        const Stage stage = jobs[i]->stage;
        StageCoverage& stats =
            stage == Stage::Vertex ? coverage.vertex : coverage.pixel;
        ++stats.distinct;
        stats.highest_semantic =
            std::max(stats.highest_semantic, outcomes[i].highest_semantic);
        stats.semantic_out_of_range += outcomes[i].semantic_out_of_range;
        stats.unused_semantic += outcomes[i].unused_semantic;
        if (outcomes[i].translated) {
            ++stats.translated;
            const Outcome& o = outcomes[i];
            stats.most_samplers = std::max(stats.most_samplers, o.samplers);
            stats.plain_samplers += o.plain_samplers;
            stats.depth_compare_samplers += o.depth_compare_samplers;
            stats.cube_samplers += o.cube_samplers;
            stats.layered_samplers += o.layered_samplers;
            stats.most_blocks = std::max(stats.most_blocks, o.blocks);
            stats.computed_block_shaders += o.computed_block_index;
            stats.most_color_outputs =
                std::max(stats.most_color_outputs, o.color_outputs);
            stats.most_input_slots =
                std::max(stats.most_input_slots, o.input_slots);
            stats.sampling_shaders += o.samplers != 0;
        } else {
            ++stats.failed;
            add_to_group(coverage.groups, outcomes[i].reason, stage, ids[i]);
        }
    }
    std::stable_sort(coverage.groups.begin(), coverage.groups.end(),
                     [](const FailureGroup& a, const FailureGroup& b) {
                         return a.count > b.count;
                     });
    return coverage;
}

std::string coverage_summary(const TranslateCoverage& coverage) {
    std::ostringstream text;
    text << "VS distinct=" << coverage.vertex.distinct
         << " translated=" << coverage.vertex.translated
         << " failed=" << coverage.vertex.failed
         << "  PS distinct=" << coverage.pixel.distinct
         << " translated=" << coverage.pixel.translated
         << " failed=" << coverage.pixel.failed << '\n';
    return text.str();
}

std::string coverage_report(const TranslateCoverage& coverage) {
    std::ostringstream text;
    text << coverage_summary(coverage) << "\nfailures by reason\n";
    for (const auto& group : coverage.groups) {
        text << group.count << "  " << group.reason << "  (VS "
             << group.vertex_count << ", PS " << group.pixel_count << ")\n";
        for (const auto& id : group.examples) {
            text << "    " << id << '\n';
        }
    }
    text << "\nhighest semantic id (0xFF marks an unused entry)\n";
    const std::pair<const char*, const StageCoverage*> stages[] = {
        {"VS", &coverage.vertex}, {"PS", &coverage.pixel}};
    for (const auto& [name, stats] : stages) {
        text << name << " " << stats->highest_semantic << ", "
             << stats->semantic_out_of_range << " shaders with an id >= "
             << kSemanticLimit << ", " << stats->unused_semantic
             << " shaders naming 0xFF\n";
    }
    text << "\nresource maxima over translated shaders\n";
    for (const auto& [name, stats] : stages) {
        text << name << " most sampler entries in one shader "
             << stats->most_samplers << "; entries by kind: plain "
             << stats->plain_samplers << ", depth compare "
             << stats->depth_compare_samplers << ", cube "
             << stats->cube_samplers << ", volume or array "
             << stats->layered_samplers << "; most uniform blocks in one shader "
             << stats->most_blocks << "; shaders with a computed block index "
             << stats->computed_block_shaders << "; most colour outputs "
             << stats->most_color_outputs << "; most vertex input slots "
             << stats->most_input_slots << "; shaders sampling textures "
             << stats->sampling_shaders << '\n';
    }
    return text.str();
}

}  // namespace nwiiu::recomp
