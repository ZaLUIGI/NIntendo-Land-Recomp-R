add_library(nwiiu_recomp STATIC
    src/runner_cli.cpp)
set_target_properties(nwiiu_recomp PROPERTIES POSITION_INDEPENDENT_CODE ON)
target_include_directories(nwiiu_recomp PUBLIC include)
target_link_libraries(nwiiu_recomp PUBLIC nwiiu_runtime)
target_compile_options(nwiiu_recomp PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)

# The command line programs are written in Rust; they go where the build keeps
# the rest of their component.
set(nl_workspace "${PROJECT_SOURCE_DIR}/rust-nl")
set(cargo_environment "${CMAKE_COMMAND}" -E env
    "NWIIU_SHADERC_LIB_DIR=${SHADERC_LIBRARY_DIRS}")
set(tool_features)
set(run_features)
if(NWIIU_NL_CORE)
    set(tool_features --features nl-tools/core-hooks)
    set(run_features --features nl-title/core-hooks)
endif()

function(nwiiu_add_cargo_program name package directory)
    set(file "${name}${CMAKE_EXECUTABLE_SUFFIX}")
    set(program "${PROJECT_BINARY_DIR}/${directory}/${file}")
    add_custom_target(${name} ALL
        COMMAND ${cargo_environment}
            "${CARGO}" build --release --package ${package} ${ARGN}
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${nl_workspace}/target/release/${file}" "${program}"
        WORKING_DIRECTORY "${nl_workspace}"
        BYPRODUCTS "${program}"
        COMMENT "Building ${name}"
        VERBATIM)
    add_dependencies(${name} nl_core_build)
endfunction()

nwiiu_add_cargo_program(nwiiu-analyze nl-analyzer nWiiUAnalyzer)
nwiiu_add_cargo_program(nwiiu-recompile nl-tools nWiiURecomp ${tool_features})
nwiiu_add_cargo_program(nwiiu-run nl-title nWiiURecomp --bin nwiiu-run ${run_features})
if(WIN32)
    find_package(SDL3 3.2 REQUIRED CONFIG)
    add_custom_target(nwiiu-run-sdl ALL
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "$<TARGET_FILE:SDL3::SDL3>"
            "${PROJECT_BINARY_DIR}/nWiiURecomp/SDL3.dll"
        VERBATIM)
    add_dependencies(nwiiu-run nwiiu-run-sdl)
endif()

set(instructions_fixture
    "${PROJECT_SOURCE_DIR}/rust-nl/nl-recompiler/fixtures/instructions.rs")
nwiiu_add_recompiled_code(recompiled_instructions "${instructions_fixture}")
add_executable(recompiled_code_test tests/recompiled_code_test.cpp
    $<TARGET_PROPERTY:recompiled_instructions,RECOMPILED_OBJECTS>)
add_dependencies(recompiled_code_test recompiled_instructions)
target_link_libraries(recompiled_code_test PRIVATE nwiiu_recomp)
target_include_directories(recompiled_code_test PRIVATE ../nWiiUAnalyzer/tests)
target_compile_definitions(recompiled_code_test PRIVATE
    NWIIU_INSTRUCTIONS_FIXTURE="${instructions_fixture}")
target_compile_options(recompiled_code_test PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)
add_test(NAME recompiled_code_test COMMAND recompiled_code_test)

add_executable(runner_cli_test tests/runner_cli_test.cpp)
target_link_libraries(runner_cli_test PRIVATE nwiiu_recomp)
target_include_directories(runner_cli_test PRIVATE ../nWiiUAnalyzer/tests)
target_compile_options(runner_cli_test PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)
add_test(NAME runner_cli_test COMMAND runner_cli_test)

add_test(NAME rust_tools_test
    COMMAND ${cargo_environment}
        "${CARGO}" test --release --package nl-analyzer --package nl-tools
        ${tool_features}
    WORKING_DIRECTORY "${nl_workspace}")

# Configures this tree with a project that nwiiu-recompile wrote.
add_test(NAME recompile_cli_test
    COMMAND ${cargo_environment}
        "NWIIU_CMAKE_COMMAND=${CMAKE_COMMAND}"
        "NWIIU_SOURCE_DIR=${CMAKE_SOURCE_DIR}"
        "${CARGO}" test --release --package nl-tools ${tool_features}
        --test cli -- --ignored
    WORKING_DIRECTORY "${nl_workspace}")

# Passes without doing anything unless NWIIU_WWHD_CONTENT names the content of
# Wind Waker HD (EU v0), whose Common/Shaders holds 292 VS and 292 PS.
add_test(NAME shader_corpus_gate_test
    COMMAND ${cargo_environment} "NWIIU_EXPECTED_SHADERS=292,292"
        "${CARGO}" test --release --package nl-tools ${tool_features}
        --test corpus_gate -- --nocapture
    WORKING_DIRECTORY "${nl_workspace}")

set_tests_properties(rust_tools_test recompile_cli_test shader_corpus_gate_test
    PROPERTIES RUN_SERIAL TRUE TIMEOUT 1800)
