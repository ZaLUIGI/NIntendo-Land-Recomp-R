
int main(int argc, char** argv) {
    try {
        std::vector<std::string_view> arguments;
        arguments.reserve(argc > 1 ? static_cast<size_t>(argc - 1) : 0);
        for (int index = 1; index < argc; ++index) {
            arguments.emplace_back(argv[index]);
        }

        const auto options = nwiiu::recomp::parse_runner_options(arguments);
        auto rpx = nwiiu::analyzer::load_rpx(options.input, profile_target());
        auto image = nwii::runtime::make_execution_image(rpx);
        image.memory.use_flat_space();
        nwii::runtime::Machine machine(image, options.title_root,
                                       options.save_root, options.shared_font,
                                       profile_hooks());
        keep_code_whole(machine);
        register_recompiled_blocks(machine.executor());
        machine.executor().set_trace_enabled(options.trace);

        nwii::runtime::ExecutionStop stop;
        bool host_closed = false;
        if (!options.window) {
            stop = machine.run(options.max_instructions,
                               nwii::runtime::kSchedulerQuantum);
        } else {
#ifdef NWIIU_NL_CORE
            if (!options.shader_pack) {
                throw std::invalid_argument(
                    "--window needs --shader-pack <file>");
            }
            nwii::runtime::Gx2RenderBridge display(
                image, machine.cafe_runtime(),
                {*options.shader_pack, options.title_root,
                 options.input.stem().string()});
#else
            nwii::runtime::WwhdRenderer display(image,
                                                machine.cafe_runtime());
#endif
            uint64_t executed = 0;
            while (executed < options.max_instructions && !host_closed) {
                const uint64_t budget =
                    std::min<uint64_t>(1'000'000,
                                       options.max_instructions - executed);
                stop = machine.run(budget,
                                   nwii::runtime::kSchedulerQuantum);
                executed += stop.instruction_count;
                host_closed = !display.pump_events();
                if (stop.category !=
                    nwii::runtime::StopCategory::instruction_budget) {
                    break;
                }
            }
            stop.instruction_count = executed;
#ifdef NWIIU_NL_CORE
            std::cout << display.summary();
#endif
        }

        std::cout << nwiiu::recomp::format_stop(stop);
        std::cout << "Native dispatches: "
                  << machine.executor().native_dispatch_count() << '\n';
        std::cout << "Native fallbacks: "
                  << machine.executor().native_fallback_count() << '\n';
        if (options.trace) {
            std::cerr << nwiiu::recomp::format_trace(stop);
        }
        return host_closed ||
                       stop.category == nwii::runtime::StopCategory::guest_exit
                   ? 0
                   : 3;
    } catch (const std::exception& error) {
        std::cerr << "INPUT ERROR: " << error.what() << '\n';
        return 2;
    }
}
