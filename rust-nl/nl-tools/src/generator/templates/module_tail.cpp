    0u,
    &run,
};
}

extern "C" const nwiiu_static_module* nwiiu_static_module_v1() {
    // A hook the runtime does not have would otherwise never fire.
    return recompiled_hooks_resolved() ? &kModule : nullptr;
}
