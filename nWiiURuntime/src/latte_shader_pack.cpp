#include "runtime/latte_shader_pack.h"

#include "nl_shader.h"

#include <stdexcept>

namespace nwii::runtime {
namespace {
std::vector<NlSamplerEntry>
sampler_entries(const std::vector<LatteSamplerEntry>& samplers) {
    std::vector<NlSamplerEntry> entries;
    for (const LatteSamplerEntry& sampler : samplers) {
        entries.push_back(
            {sampler.unit, static_cast<NlSamplerKind>(sampler.kind)});
    }
    return entries;
}

std::vector<LatteSamplerEntry> samplers_of(const NlPackedShader& shader) {
    std::vector<LatteSamplerEntry> samplers;
    for (const NlSamplerEntry& entry :
         std::span{shader.samplers, shader.sampler_count}) {
        samplers.push_back(
            {entry.unit, static_cast<LatteSamplerKind>(entry.kind)});
    }
    return samplers;
}
} // namespace

void LatteShaderPackWriter::Free::operator()(NlShaderPackWriter* writer) const {
    nl_shader_pack_writer_free(writer);
}

LatteShaderPackWriter::LatteShaderPackWriter()
    : writer_(nl_shader_pack_writer_create()) {}

void LatteShaderPackWriter::add_vertex(const LatteProgramId& id,
                                       const LatteVertexStage& stage) {
    std::vector<NlVertexSlot> slots;
    for (const LatteVertexSlot& slot : stage.input_slots) {
        slots.push_back({slot.slot, slot.semantic});
    }
    const auto samplers = sampler_entries(stage.samplers);
    NlPackedShader shader{};
    shader.spirv = stage.spirv.data();
    shader.spirv_count = stage.spirv.size();
    shader.input_slots = slots.data();
    shader.input_slot_count = slots.size();
    shader.outputs = stage.output_semantics.data();
    shader.output_count = stage.output_semantics.size();
    shader.samplers = samplers.data();
    shader.sampler_count = samplers.size();
    shader.uniform_blocks = stage.uniform_blocks.data();
    shader.uniform_block_count = stage.uniform_blocks.size();
    nl_shader_pack_writer_add(writer_.get(), id.data(), kProgramStageVertex,
                              &shader);
}

void LatteShaderPackWriter::add_pixel(const LatteProgramId& id,
                                      const LattePixelStage& stage) {
    std::vector<NlPixelInput> inputs;
    for (const LattePixelInput& input : stage.inputs) {
        inputs.push_back({input.semantic, input.default_value, input.flat,
                          input.linear, input.centroid, input.position});
    }
    const auto samplers = sampler_entries(stage.samplers);
    NlPackedShader shader{};
    shader.spirv = stage.spirv.data();
    shader.spirv_count = stage.spirv.size();
    shader.pixel_inputs = inputs.data();
    shader.pixel_input_count = inputs.size();
    shader.outputs = stage.color_outputs.data();
    shader.output_count = stage.color_outputs.size();
    shader.samplers = samplers.data();
    shader.sampler_count = samplers.size();
    shader.uniform_blocks = stage.uniform_blocks.data();
    shader.uniform_block_count = stage.uniform_blocks.size();
    nl_shader_pack_writer_add(writer_.get(), id.data(), kProgramStagePixel,
                              &shader);
}

std::vector<uint8_t> LatteShaderPackWriter::serialize() const {
    size_t length = 0;
    NlReason reason{};
    const uint8_t* bytes =
        nl_shader_pack_writer_bytes(writer_.get(), &length, &reason);
    if (bytes == nullptr) {
        throw std::invalid_argument(reason.text);
    }
    return {bytes, bytes + length};
}

void LatteShaderPack::Free::operator()(NlShaderPack* pack) const {
    nl_shader_pack_free(pack);
}

bool LatteShaderPack::parse(std::span<const uint8_t> bytes,
                            std::string& error) {
    NlReason reason{};
    pack_.reset(nl_shader_pack_parse(bytes.data(), bytes.size(), &reason));
    if (!pack_) {
        error = reason.text;
    }
    return pack_ != nullptr;
}

bool LatteShaderPack::load_file(const std::filesystem::path& path,
                                std::string& error) {
    const std::u8string name = path.u8string();
    NlReason reason{};
    pack_.reset(
        nl_shader_pack_load(reinterpret_cast<const uint8_t*>(name.data()),
                            name.size(), &reason));
    if (!pack_) {
        error = reason.text;
    }
    return pack_ != nullptr;
}

size_t LatteShaderPack::size() const {
    return pack_ ? nl_shader_pack_size(pack_.get()) : 0;
}

std::optional<LatteVertexShaderView>
LatteShaderPack::find_vertex(const LatteProgramId& id) const {
    NlPackedShader shader{};
    if (!pack_ || !nl_shader_pack_find(pack_.get(), id.data(),
                                       kProgramStageVertex, &shader)) {
        return std::nullopt;
    }
    LatteVertexShaderView view;
    view.spirv = {shader.spirv, shader.spirv_count};
    for (const NlVertexSlot& slot :
         std::span{shader.input_slots, shader.input_slot_count}) {
        view.input_slots.push_back({slot.slot, slot.semantic});
    }
    view.output_semantics = {shader.outputs, shader.output_count};
    view.samplers = samplers_of(shader);
    view.uniform_blocks = {shader.uniform_blocks, shader.uniform_block_count};
    return view;
}

std::optional<LattePixelShaderView>
LatteShaderPack::find_pixel(const LatteProgramId& id) const {
    NlPackedShader shader{};
    if (!pack_ || !nl_shader_pack_find(pack_.get(), id.data(),
                                       kProgramStagePixel, &shader)) {
        return std::nullopt;
    }
    LattePixelShaderView view;
    view.spirv = {shader.spirv, shader.spirv_count};
    for (const NlPixelInput& input :
         std::span{shader.pixel_inputs, shader.pixel_input_count}) {
        view.inputs.push_back({input.semantic, input.default_value, input.flat,
                               input.linear, input.centroid, input.position});
    }
    view.color_outputs = {shader.outputs, shader.output_count};
    view.samplers = samplers_of(shader);
    view.uniform_blocks = {shader.uniform_blocks, shader.uniform_block_count};
    return view;
}
} // namespace nwii::runtime
