find_package(PkgConfig REQUIRED)
pkg_check_modules(SHADERC REQUIRED IMPORTED_TARGET shaderc)

add_library(nwiiu_runtime STATIC src/memory.cpp src/flat_guest_space.cpp src/execution_image.cpp
                                  src/ppc_semantics.cpp src/executor.cpp
                                  src/cafe_runtime.cpp src/cafe_proc_ui.cpp
                                  src/gx2_runtime.cpp
                                  src/latte_surface.cpp src/latte_shader.cpp
                                  src/latte_shader_emitter.cpp
                                  src/latte_shader_alu.cpp
                                  src/latte_shader_fetch.cpp
                                  src/latte_shader_pack.cpp
                                  src/latte_program_id.cpp
                                  src/gx2_vertex_fetch.cpp
                                  src/gx2_shader_lookup.cpp
                                  src/gx2_texture_data.cpp
                                  src/gx2_draw_description.cpp
                                  src/gx2_commands.cpp
                                  src/gx2_display_lists.cpp
                                  src/gx2_surface_copy.cpp
                                  src/gx2_draw_bindings.cpp
                                  src/cafe_coreinit.cpp src/cafe_alarm.cpp
                                  src/cafe_filesystem.cpp src/cafe_olv.cpp
                                  src/cafe_locked_cache.cpp src/cafe_serial_interface.cpp
                                  src/cafe_video_interface.cpp src/cafe_register_bus.cpp
                                  src/cafe_system_info.cpp src/cafe_driver_registry.cpp src/cafe_kpad_settings.cpp src/cafe_vpad_settings.cpp src/cafe_wpad.cpp
                                  src/cafe_padscore.cpp src/cafe_act.cpp
                                  src/cafe_camera.cpp src/cafe_mic.cpp
                                  src/cafe_nn_boss.cpp src/cafe_process.cpp
                                  src/cafe_report.cpp
                                  src/cafe_sysapp.cpp src/cafe_zlib.cpp
                                  src/machine.cpp src/native_hooks.cpp
                                  src/patch_guard.cpp)
set_target_properties(nwiiu_runtime PROPERTIES POSITION_INDEPENDENT_CODE ON)
target_include_directories(nwiiu_runtime PUBLIC include)
target_link_libraries(nwiiu_runtime PUBLIC nwiiu_analyzer OpenSSL::Crypto
                      PkgConfig::SHADERC ZLIB::ZLIB)
target_compile_options(nwiiu_runtime PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)

find_program(CARGO cargo REQUIRED)
set(nl_workspace "${PROJECT_SOURCE_DIR}/rust-nl")
set(nl_core_library
    "${nl_workspace}/target/release/${CMAKE_STATIC_LIBRARY_PREFIX}nl_core${CMAKE_STATIC_LIBRARY_SUFFIX}")
# Cargo decides what is stale, so this runs on every build.
add_custom_target(nl_core_build
    COMMAND "${CARGO}" build --release --package nl-ffi
    WORKING_DIRECTORY "${nl_workspace}"
    BYPRODUCTS "${nl_core_library}"
    COMMENT "Building the Nintendo Land core")
add_dependencies(nwiiu_runtime nl_core_build)
target_include_directories(nwiiu_runtime PRIVATE
    "${nl_workspace}/nl-files/include"
    "${nl_workspace}/nl-kernel/include")
target_link_libraries(nwiiu_runtime PUBLIC "${nl_core_library}")
# What Rust's standard library needs from the system.
if(WIN32)
    target_link_libraries(nwiiu_runtime PUBLIC
        kernel32 ntdll userenv ws2_32 dbghelp synchronization)
else()
    find_package(SDL3 3.2 REQUIRED CONFIG)
    target_link_libraries(nwiiu_runtime PUBLIC $<LINK_ONLY:SDL3::SDL3>
        ${CMAKE_DL_LIBS} pthread m)
endif()

option(NWIIU_NL_CORE "Link the Nintendo Land core from rust-nl for the nl_* hooks" OFF)
if(NWIIU_NL_CORE)
    target_sources(nwiiu_runtime PRIVATE src/nl_hooks.cpp
        src/gx2_render_bridge.cpp src/gx2_render_draw.cpp
        src/gx2_render_textures.cpp)
    target_compile_definitions(nwiiu_runtime PRIVATE NWIIU_NL_CORE)
    target_include_directories(nwiiu_runtime PRIVATE "${nl_workspace}/nl-ffi/include"
        "${nl_workspace}/nl-render/include")
    # The renderer test compares the Rust declarations with SDL's headers.
    find_package(SDL3 3.2 REQUIRED CONFIG)
    add_executable(gx2_render_test tests/gx2_render_test.cpp)
    target_link_libraries(gx2_render_test PRIVATE nwiiu_runtime SDL3::SDL3)
    target_include_directories(gx2_render_test PRIVATE ../nWiiUAnalyzer/tests src
        "${nl_workspace}/nl-render/include")
    add_test(NAME gx2_render_test COMMAND gx2_render_test)
    set_tests_properties(gx2_render_test PROPERTIES SKIP_RETURN_CODE 77)
endif()

add_executable(memory_test tests/memory_test.cpp)
target_link_libraries(memory_test PRIVATE nwiiu_runtime)
target_include_directories(memory_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME memory_test COMMAND memory_test)

add_executable(patch_guard_test tests/patch_guard_test.cpp)
target_link_libraries(patch_guard_test PRIVATE nwiiu_runtime)
target_include_directories(patch_guard_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME patch_guard_test COMMAND patch_guard_test)

add_executable(paired_single_test tests/paired_single_test.cpp)
target_link_libraries(paired_single_test PRIVATE nwiiu_runtime)
target_include_directories(paired_single_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME paired_single_test COMMAND paired_single_test)

add_executable(reservation_test tests/reservation_test.cpp)
target_link_libraries(reservation_test PRIVATE nwiiu_runtime)
target_include_directories(reservation_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME reservation_test COMMAND reservation_test)

add_executable(execution_image_test tests/execution_image_test.cpp)
target_link_libraries(execution_image_test PRIVATE nwiiu_runtime)
target_include_directories(execution_image_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME execution_image_test COMMAND execution_image_test)

add_executable(executor_test tests/executor_test.cpp)
target_link_libraries(executor_test PRIVATE nwiiu_runtime)
target_include_directories(executor_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME executor_test COMMAND executor_test)

add_executable(cafe_runtime_test tests/cafe_runtime_test.cpp)
target_link_libraries(cafe_runtime_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_runtime_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_runtime_test COMMAND cafe_runtime_test)

add_executable(cafe_proc_ui_test tests/cafe_proc_ui_test.cpp)
target_link_libraries(cafe_proc_ui_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_proc_ui_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_proc_ui_test COMMAND cafe_proc_ui_test)

add_executable(gx2_runtime_test tests/gx2_runtime_test.cpp)
target_link_libraries(gx2_runtime_test PRIVATE nwiiu_runtime)
target_include_directories(gx2_runtime_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME gx2_runtime_test COMMAND gx2_runtime_test)

add_executable(latte_surface_test tests/latte_surface_test.cpp)
target_link_libraries(latte_surface_test PRIVATE nwiiu_runtime)
target_include_directories(latte_surface_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME latte_surface_test COMMAND latte_surface_test)

add_executable(latte_shader_test tests/latte_shader_test.cpp)
target_link_libraries(latte_shader_test PRIVATE nwiiu_runtime)
target_include_directories(latte_shader_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME latte_shader_test COMMAND latte_shader_test)

add_executable(latte_shader_pack_test tests/latte_shader_pack_test.cpp)
target_link_libraries(latte_shader_pack_test PRIVATE nwiiu_runtime)
target_include_directories(latte_shader_pack_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME latte_shader_pack_test COMMAND latte_shader_pack_test)

add_executable(gx2_vertex_fetch_test tests/gx2_vertex_fetch_test.cpp)
target_link_libraries(gx2_vertex_fetch_test PRIVATE nwiiu_runtime)
target_include_directories(gx2_vertex_fetch_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME gx2_vertex_fetch_test COMMAND gx2_vertex_fetch_test)

add_executable(gx2_shader_lookup_test tests/gx2_shader_lookup_test.cpp)
target_link_libraries(gx2_shader_lookup_test PRIVATE nwiiu_runtime)
target_include_directories(gx2_shader_lookup_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME gx2_shader_lookup_test COMMAND gx2_shader_lookup_test)

add_executable(gx2_texture_data_test tests/gx2_texture_data_test.cpp)
target_link_libraries(gx2_texture_data_test PRIVATE nwiiu_runtime)
target_include_directories(gx2_texture_data_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME gx2_texture_data_test COMMAND gx2_texture_data_test)

add_executable(gx2_draw_description_test tests/gx2_draw_description_test.cpp)
target_link_libraries(gx2_draw_description_test PRIVATE nwiiu_runtime)
target_include_directories(gx2_draw_description_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME gx2_draw_description_test COMMAND gx2_draw_description_test)

add_executable(cafe_coreinit_test tests/cafe_coreinit_test.cpp)
target_link_libraries(cafe_coreinit_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_coreinit_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_coreinit_test COMMAND cafe_coreinit_test)

add_executable(cafe_locked_cache_test tests/cafe_locked_cache_test.cpp)
target_link_libraries(cafe_locked_cache_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_locked_cache_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_locked_cache_test COMMAND cafe_locked_cache_test)

add_executable(cafe_serial_interface_test tests/cafe_serial_interface_test.cpp)
target_link_libraries(cafe_serial_interface_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_serial_interface_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_serial_interface_test COMMAND cafe_serial_interface_test)

add_executable(cafe_video_interface_test tests/cafe_video_interface_test.cpp)
target_link_libraries(cafe_video_interface_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_video_interface_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_video_interface_test COMMAND cafe_video_interface_test)

add_executable(cafe_system_info_test tests/cafe_system_info_test.cpp)
target_link_libraries(cafe_system_info_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_system_info_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_system_info_test COMMAND cafe_system_info_test)

add_executable(cafe_driver_registry_test tests/cafe_driver_registry_test.cpp)
target_link_libraries(cafe_driver_registry_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_driver_registry_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_driver_registry_test COMMAND cafe_driver_registry_test)

add_executable(cafe_kpad_settings_test tests/cafe_kpad_settings_test.cpp)
target_link_libraries(cafe_kpad_settings_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_kpad_settings_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_kpad_settings_test COMMAND cafe_kpad_settings_test)

add_executable(cafe_vpad_settings_test tests/cafe_vpad_settings_test.cpp)
target_link_libraries(cafe_vpad_settings_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_vpad_settings_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_vpad_settings_test COMMAND cafe_vpad_settings_test)

add_executable(cafe_wpad_test tests/cafe_wpad_test.cpp)
target_link_libraries(cafe_wpad_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_wpad_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_wpad_test COMMAND cafe_wpad_test)

add_executable(cafe_heap_test tests/cafe_heap_test.cpp)
target_link_libraries(cafe_heap_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_heap_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_heap_test COMMAND cafe_heap_test)

add_executable(machine_test tests/machine_test.cpp)
target_link_libraries(machine_test PRIVATE nwiiu_runtime)
target_include_directories(machine_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME machine_test COMMAND machine_test)

add_executable(cafe_filesystem_test tests/cafe_filesystem_test.cpp)
target_link_libraries(cafe_filesystem_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_filesystem_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_filesystem_test COMMAND cafe_filesystem_test)

add_executable(cafe_olv_test tests/cafe_olv_test.cpp)
target_link_libraries(cafe_olv_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_olv_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_olv_test COMMAND cafe_olv_test)

add_executable(boot_trace_test tests/boot_trace_test.cpp)
target_link_libraries(boot_trace_test PRIVATE nwiiu_runtime)
target_include_directories(boot_trace_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME boot_trace_test COMMAND boot_trace_test)

add_executable(cafe_padscore_test tests/cafe_padscore_test.cpp)
target_link_libraries(cafe_padscore_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_padscore_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_padscore_test COMMAND cafe_padscore_test)

add_executable(cafe_act_test tests/cafe_act_test.cpp)
target_link_libraries(cafe_act_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_act_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_act_test COMMAND cafe_act_test)

add_executable(cafe_camera_test tests/cafe_camera_test.cpp)
target_link_libraries(cafe_camera_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_camera_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_camera_test COMMAND cafe_camera_test)

add_executable(cafe_mic_test tests/cafe_mic_test.cpp)
target_link_libraries(cafe_mic_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_mic_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_mic_test COMMAND cafe_mic_test)

add_executable(cafe_nn_boss_test tests/cafe_nn_boss_test.cpp)
target_link_libraries(cafe_nn_boss_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_nn_boss_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_nn_boss_test COMMAND cafe_nn_boss_test)

add_executable(cafe_process_test tests/cafe_process_test.cpp)
target_link_libraries(cafe_process_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_process_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_process_test COMMAND cafe_process_test)

add_executable(gx2_commands_test tests/gx2_commands_test.cpp)
target_link_libraries(gx2_commands_test PRIVATE nwiiu_runtime)
target_include_directories(gx2_commands_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME gx2_commands_test COMMAND gx2_commands_test)

add_executable(gx2_surface_copy_test tests/gx2_surface_copy_test.cpp)
target_link_libraries(gx2_surface_copy_test PRIVATE nwiiu_runtime)
target_include_directories(gx2_surface_copy_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME gx2_surface_copy_test COMMAND gx2_surface_copy_test)

add_executable(cafe_report_test tests/cafe_report_test.cpp)
target_link_libraries(cafe_report_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_report_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_report_test COMMAND cafe_report_test)

add_executable(cafe_sysapp_test tests/cafe_sysapp_test.cpp)
target_link_libraries(cafe_sysapp_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_sysapp_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_sysapp_test COMMAND cafe_sysapp_test)

add_executable(cafe_zlib_test tests/cafe_zlib_test.cpp)
target_link_libraries(cafe_zlib_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_zlib_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_zlib_test COMMAND cafe_zlib_test)

add_executable(cafe_nn_save_test tests/cafe_nn_save_test.cpp)
target_link_libraries(cafe_nn_save_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_nn_save_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_nn_save_test COMMAND cafe_nn_save_test)
