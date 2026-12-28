// One indexed load rather than a binary search over every block.
// The search was about nineteen dependent random accesses into a
// table far larger than L2, and it runs once per recompiled
// block: measured at 146ns against 13ns for this table, it was
// the majority of the module's run time.
nwii::runtime::NativeThunk find_recompiled_block(uint32_t address) {
    static const std::vector<nwii::runtime::NativeThunk> index = [] {
        std::vector<nwii::runtime::NativeThunk> table(
            (kBlockRangeHi - kBlockRangeLo) / 4, nullptr);
        for (const auto& entry : kRecompiledBlocks) {
            table[(entry.address - kBlockRangeLo) / 4] = entry.thunk;
        }
        return table;
    }();
    if (address < kBlockRangeLo || address >= kBlockRangeHi ||
        (address & 3u) != 0u) {
        return nullptr;
    }
    return index[(address - kBlockRangeLo) / 4];
}

void register_recompiled_blocks(nwii::runtime::Executor& executor) {
