find_package(PkgConfig REQUIRED)
pkg_check_modules(SHADERC REQUIRED IMPORTED_TARGET shaderc)

add_library(nwiiu_runtime STATIC src/memory.cpp src/execution_image.cpp
                                  src/executor.cpp
                                  src/cafe_runtime.cpp
                                  src/cafe_audio.cpp
                                  src/gx2_runtime.cpp
                                  src/latte_shader.cpp
                                  src/latte_shader_pack.cpp
                                  src/latte_program_id.cpp
                                  src/cafe_coreinit.cpp
                                  src/rust_library.cpp
                                  src/machine.cpp
                                  src/machine_threads.cpp
                                  src/native_hooks.cpp)
set_target_properties(nwiiu_runtime PROPERTIES POSITION_INDEPENDENT_CODE ON)
target_include_directories(nwiiu_runtime PUBLIC include)
target_link_libraries(nwiiu_runtime PUBLIC nwiiu_analyzer)
target_compile_options(nwiiu_runtime PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)

find_program(CARGO cargo REQUIRED)
set(nl_workspace "${PROJECT_SOURCE_DIR}/rust-nl")
set(nl_core_library
    "${nl_workspace}/target/release/${CMAKE_STATIC_LIBRARY_PREFIX}nl_core${CMAKE_STATIC_LIBRARY_SUFFIX}")
set(nl_ppc_library "${nl_workspace}/target/release/libnl_ppc.rlib")
# Cargo decides what is stale, so this runs on every build.
add_custom_target(nl_core_build
    COMMAND "${CMAKE_COMMAND}" -E env "NWIIU_SHADERC_LIB_DIR=${SHADERC_LIBRARY_DIRS}"
        "${CARGO}" build --release --package nl-ffi --package nl-ppc
    WORKING_DIRECTORY "${nl_workspace}"
    BYPRODUCTS "${nl_core_library}" "${nl_ppc_library}"
    COMMENT "Building the Nintendo Land core")
add_dependencies(nwiiu_runtime nl_core_build)
target_include_directories(nwiiu_runtime PRIVATE
    "${nl_workspace}/nl-coreinit/include"
    "${nl_workspace}/nl-files/include"
    "${nl_workspace}/nl-gx2/include"
    "${nl_workspace}/nl-kernel/include"
    "${nl_workspace}/nl-machine/include"
    "${nl_workspace}/nl-shader/include"
    "${nl_workspace}/nl-sound/include"
    "${nl_workspace}/nl-system/include")
target_include_directories(nwiiu_runtime PUBLIC
    "${nl_workspace}/nl-guest/include"
    "${nl_workspace}/nl-ppc/include"
    "${nl_workspace}/nl-surface/include")
# After the core, which calls it.
target_link_libraries(nwiiu_runtime PUBLIC "${nl_core_library}"
    PkgConfig::SHADERC)

# The rustup shim would look the toolchain up again for every file.
execute_process(COMMAND rustc --print sysroot
    WORKING_DIRECTORY "${nl_workspace}"
    OUTPUT_VARIABLE nl_rust_sysroot OUTPUT_STRIP_TRAILING_WHITESPACE
    COMMAND_ERROR_IS_FATAL ANY)
file(TO_CMAKE_PATH "${nl_rust_sysroot}/bin/rustc${CMAKE_EXECUTABLE_SUFFIX}" nl_rustc)
set(NWIIU_RUSTC "${nl_rustc}" CACHE INTERNAL "Compiler for recompiled code")
set(NWIIU_PPC_LIBRARY "${nl_ppc_library}" CACHE INTERNAL "Instructions for recompiled code")

# Compiles files of recompiled code and gives their objects to `target`. The
# functions they share come with the runtime.
function(nwiiu_add_recompiled_code target)
    set(objects)
    foreach(source IN LISTS ARGN)
        get_filename_component(name "${source}" NAME_WE)
        set(object "${CMAKE_CURRENT_BINARY_DIR}/${target}.dir/${name}${CMAKE_CXX_OUTPUT_EXTENSION}")
        add_custom_command(OUTPUT "${object}"
            COMMAND "${NWIIU_RUSTC}" --edition 2024 --crate-type lib
                --crate-name "${name}" --emit "obj=${object}"
                -C opt-level=3 -C codegen-units=1
                --extern "nl_ppc=${NWIIU_PPC_LIBRARY}" "${source}"
            DEPENDS "${source}" "${NWIIU_PPC_LIBRARY}"
            COMMENT "Building recompiled code ${name}"
            VERBATIM)
        list(APPEND objects "${object}")
    endforeach()
    file(MAKE_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/${target}.dir")
    add_custom_target(${target} DEPENDS ${objects})
    add_dependencies(${target} nl_core_build)
    set_target_properties(${target} PROPERTIES RECOMPILED_OBJECTS "${objects}")
endfunction()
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
    target_sources(nwiiu_runtime PRIVATE src/gx2_render_bridge.cpp)
    target_compile_definitions(nwiiu_runtime PRIVATE NWIIU_NL_CORE)
    target_include_directories(nwiiu_runtime PRIVATE "${nl_workspace}/nl-ffi/include"
        "${nl_workspace}/nl-draw/include"
        "${nl_workspace}/nl-render/include")
    # The renderer test compares the Rust declarations with SDL's headers.
    find_package(SDL3 3.2 REQUIRED CONFIG)
    add_executable(gx2_render_test tests/gx2_render_test.cpp)
    target_link_libraries(gx2_render_test PRIVATE nwiiu_runtime SDL3::SDL3)
    target_include_directories(gx2_render_test PRIVATE ../nWiiUAnalyzer/tests src
        "${nl_workspace}/nl-draw/include"
        "${nl_workspace}/nl-render/include"
        "${nl_workspace}/nl-shader/include")
    add_test(NAME gx2_render_test COMMAND gx2_render_test)
    set_tests_properties(gx2_render_test PROPERTIES SKIP_RETURN_CODE 77)
endif()

# What a recompiled program is made with: Rust from its main function on.
set(nl_title_folder "${nl_workspace}/target/release")
set(nl_title_library
    "${nl_title_folder}/${CMAKE_STATIC_LIBRARY_PREFIX}nl_title${CMAKE_STATIC_LIBRARY_SUFFIX}")
set(nl_title_metadata "${nl_title_folder}/libnl_title.rlib")
set(nl_title_arguments "${PROJECT_BINARY_DIR}/nl_title.args")
set(nl_title_features)
if(NWIIU_NL_CORE)
    set(nl_title_features nl-title/core-hooks)
endif()
add_custom_target(nl_title_build
    COMMAND "${CMAKE_COMMAND}" -E env "NWIIU_SHADERC_LIB_DIR=${SHADERC_LIBRARY_DIRS}"
        "${CMAKE_COMMAND}" "-DCARGO=${CARGO}" "-DFEATURES=${nl_title_features}"
        "-DARGUMENTS=${nl_title_arguments}"
        -P "${CMAKE_CURRENT_SOURCE_DIR}/build_title.cmake"
    WORKING_DIRECTORY "${nl_workspace}"
    BYPRODUCTS "${nl_title_library}" "${nl_title_metadata}" "${nl_title_arguments}"
    COMMENT "Building the program crate"
    VERBATIM)
# One cargo at a time.
add_dependencies(nl_title_build nl_core_build)
set(NWIIU_TITLE_LIBRARY "${nl_title_library}" CACHE INTERNAL "Rust side of a recompiled program")
set(NWIIU_TITLE_METADATA "${nl_title_metadata}" CACHE INTERNAL "Its interface")
set(NWIIU_TITLE_ARGUMENTS "${nl_title_arguments}" CACHE INTERNAL "Where its libraries are")

# Makes the program `target` of a recompiled game from its main.rs, the files
# that one includes and the objects of the code target.
function(nwiiu_add_title_program target code main)
    set(object "${CMAKE_CURRENT_BINARY_DIR}/${target}.dir/program${CMAKE_CXX_OUTPUT_EXTENSION}")
    add_custom_command(OUTPUT "${object}"
        COMMAND "${NWIIU_RUSTC}" --edition 2024 --crate-type lib
            --crate-name program --emit "obj=${object}"
            -C opt-level=3 -C codegen-units=1
            --extern "nl_title=${NWIIU_TITLE_METADATA}"
            "@${NWIIU_TITLE_ARGUMENTS}" "${main}"
        DEPENDS "${main}" ${ARGN} "${NWIIU_TITLE_METADATA}"
        COMMENT "Building the program of ${target}"
        VERBATIM)
    add_executable(${target} "${object}"
        $<TARGET_PROPERTY:${code},RECOMPILED_OBJECTS>)
    set_target_properties(${target} PROPERTIES LINKER_LANGUAGE CXX)
    add_dependencies(${target} ${code} nl_title_build)
    find_package(SDL3 3.2 REQUIRED CONFIG)
    find_package(PkgConfig REQUIRED)
    pkg_check_modules(SHADERC REQUIRED IMPORTED_TARGET shaderc)
    target_link_libraries(${target} PRIVATE "${NWIIU_TITLE_LIBRARY}"
        PkgConfig::SHADERC SDL3::SDL3)
    if(WIN32)
        # No object here asks for the C runtime by itself.
        target_link_libraries(${target} PRIVATE
            kernel32 ntdll userenv ws2_32 dbghelp synchronization
            msvcrt vcruntime ucrt)
    else()
        target_link_libraries(${target} PRIVATE ${CMAKE_DL_LIBS} pthread m)
    endif()
endfunction()

add_executable(memory_test tests/memory_test.cpp)
target_link_libraries(memory_test PRIVATE nwiiu_runtime)
target_include_directories(memory_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME memory_test COMMAND memory_test)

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

add_executable(gx2_runtime_test tests/gx2_runtime_test.cpp)
target_link_libraries(gx2_runtime_test PRIVATE nwiiu_runtime)
target_include_directories(gx2_runtime_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME gx2_runtime_test COMMAND gx2_runtime_test)

add_executable(latte_shader_test tests/latte_shader_test.cpp)
target_link_libraries(latte_shader_test PRIVATE nwiiu_runtime)
target_include_directories(latte_shader_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME latte_shader_test COMMAND latte_shader_test)

add_executable(latte_shader_pack_test tests/latte_shader_pack_test.cpp)
target_link_libraries(latte_shader_pack_test PRIVATE nwiiu_runtime)
target_include_directories(latte_shader_pack_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME latte_shader_pack_test COMMAND latte_shader_pack_test)

add_executable(cafe_coreinit_test tests/cafe_coreinit_test.cpp)
target_link_libraries(cafe_coreinit_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_coreinit_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_coreinit_test COMMAND cafe_coreinit_test)

add_executable(cafe_locked_cache_test tests/cafe_locked_cache_test.cpp)
target_link_libraries(cafe_locked_cache_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_locked_cache_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_locked_cache_test COMMAND cafe_locked_cache_test)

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

add_executable(boot_trace_test tests/boot_trace_test.cpp)
target_link_libraries(boot_trace_test PRIVATE nwiiu_runtime)
target_include_directories(boot_trace_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME boot_trace_test COMMAND boot_trace_test)

add_executable(cafe_camera_test tests/cafe_camera_test.cpp)
target_link_libraries(cafe_camera_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_camera_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_camera_test COMMAND cafe_camera_test)

add_executable(cafe_mic_test tests/cafe_mic_test.cpp)
target_link_libraries(cafe_mic_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_mic_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_mic_test COMMAND cafe_mic_test)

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

add_executable(cafe_nn_save_test tests/cafe_nn_save_test.cpp)
target_link_libraries(cafe_nn_save_test PRIVATE nwiiu_runtime)
target_include_directories(cafe_nn_save_test PRIVATE ../nWiiUAnalyzer/tests)
add_test(NAME cafe_nn_save_test COMMAND cafe_nn_save_test)
