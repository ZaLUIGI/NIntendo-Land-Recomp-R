bool recompiled_hooks_resolved() {
    return std::all_of(
        kProfileHooks.begin(), kProfileHooks.end(),
        [](const ProfileHook& hook) {
            return nwii::runtime::find_native_hook(hook.name) != nullptr;
        });
}

extern "C" nwii::runtime::NativeThunk nl_recompiled_hook(uint32_t address) {
    // The host's differential check replays each block on its
    // interpreter, which knows nothing of hooks.
    if (std::getenv("NWIIU_DIFF") != nullptr) {
        return nullptr;
    }
    for (const auto& hook : kProfileHooks) {
        if (hook.address == address) {
            return nwii::runtime::find_native_hook(hook.name);
        }
    }
    return nullptr;
}
