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
set(recompiled_test_obj
    "${CMAKE_CURRENT_BINARY_DIR}/recompiled_code_test.dir/recompiled_code_test${CMAKE_CXX_OUTPUT_EXTENSION}")
file(MAKE_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/recompiled_code_test.dir")
add_custom_command(OUTPUT "${recompiled_test_obj}"
    COMMAND "${CMAKE_COMMAND}" -E env
        "NWIIU_INSTRUCTIONS_FIXTURE=${instructions_fixture}"
        "${NWIIU_RUSTC}" --edition 2024 --crate-name recompiled_code_test
        --emit "obj=${recompiled_test_obj}" -C opt-level=2
        --extern "nl_ppc=${NWIIU_PPC_LIBRARY}"
        "${CMAKE_CURRENT_SOURCE_DIR}/tests/recompiled_code_test.rs"
    DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/tests/recompiled_code_test.rs"
        "${NWIIU_PPC_LIBRARY}" "${instructions_fixture}"
    COMMENT "Building recompiled_code_test"
    VERBATIM)
add_executable(recompiled_code_test "${recompiled_test_obj}"
    $<TARGET_PROPERTY:recompiled_instructions,RECOMPILED_OBJECTS>)
set_target_properties(recompiled_code_test PROPERTIES LINKER_LANGUAGE CXX)
add_dependencies(recompiled_code_test recompiled_instructions nl_core_build)
find_package(PkgConfig REQUIRED)
pkg_check_modules(SHADERC REQUIRED IMPORTED_TARGET shaderc)
target_link_libraries(recompiled_code_test PRIVATE "${NWIIU_CORE_LIBRARY}"
    PkgConfig::SHADERC)
if(WIN32)
    target_link_libraries(recompiled_code_test PRIVATE
        kernel32 ntdll userenv ws2_32 dbghelp synchronization
        msvcrt vcruntime ucrt)
else()
    find_package(SDL3 3.2 REQUIRED CONFIG)
    target_link_libraries(recompiled_code_test PRIVATE SDL3::SDL3
        ${CMAKE_DL_LIBS} pthread m)
endif()
add_test(NAME recompiled_code_test COMMAND recompiled_code_test)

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
