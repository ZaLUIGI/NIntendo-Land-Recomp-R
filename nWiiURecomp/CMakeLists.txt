add_library(nwiiu_recomp STATIC
    src/project_generator.cpp
    src/recompile_cli.cpp
    src/runner_cli.cpp
    src/shader_corpus.cpp
    src/shader_gfd.cpp
    src/shader_identity.cpp
    src/shader_pack_build.cpp
    src/shader_sarc.cpp
    src/shader_sharcfb.cpp
    src/shader_translate.cpp
    src/shader_walk.cpp
    src/shader_yaz0.cpp)
set_target_properties(nwiiu_recomp PROPERTIES POSITION_INDEPENDENT_CODE ON)
target_include_directories(nwiiu_recomp PUBLIC include)
find_package(Threads REQUIRED)
target_include_directories(nwiiu_recomp PRIVATE
    "${PROJECT_SOURCE_DIR}/rust-nl/nl-guest/include"
    "${PROJECT_SOURCE_DIR}/rust-nl/nl-recompiler/include")
target_link_libraries(nwiiu_recomp PUBLIC nwiiu_runtime Threads::Threads)
target_compile_options(nwiiu_recomp PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)

add_executable(nwiiu-run src/main.cpp)
target_link_libraries(nwiiu-run PRIVATE nwiiu_recomp)
target_compile_options(nwiiu-run PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)

add_executable(nwiiu-recompile src/recompile_main.cpp)
target_link_libraries(nwiiu-recompile PRIVATE nwiiu_recomp)
target_compile_options(nwiiu-recompile PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)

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

add_executable(project_generator_test tests/project_generator_test.cpp)
target_link_libraries(project_generator_test PRIVATE nwiiu_recomp)
target_include_directories(project_generator_test PRIVATE ../nWiiUAnalyzer/tests)
target_compile_options(project_generator_test PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)
add_test(NAME project_generator_test COMMAND project_generator_test)

add_executable(recompile_cli_test tests/recompile_cli_test.cpp)
target_link_libraries(recompile_cli_test PRIVATE nwiiu_recomp)
target_include_directories(recompile_cli_test PRIVATE ../nWiiUAnalyzer/tests)
target_compile_definitions(recompile_cli_test PRIVATE
    NWIIU_CMAKE_COMMAND="${CMAKE_COMMAND}"
    NWIIU_SOURCE_DIR="${CMAKE_SOURCE_DIR}")
target_compile_options(recompile_cli_test PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)
add_test(NAME recompile_cli_test COMMAND recompile_cli_test)

# Shader AOT tests. Helper defined once; every later shader test is one line.
# Mirrors add_nwiiu_test in nWiiUAnalyzer/CMakeLists.txt:20-26.
function(add_shader_test name source)
    add_executable(${name} ${source})
    target_link_libraries(${name} PRIVATE nwiiu_recomp)
    target_include_directories(${name} PRIVATE ../nWiiUAnalyzer/tests)
    target_compile_options(${name} PRIVATE
        $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>)
    add_test(NAME ${name} COMMAND ${name})
endfunction()

add_shader_test(shader_yaz0_test tests/shader_yaz0_test.cpp)
add_shader_test(shader_sarc_test tests/shader_sarc_test.cpp)
add_shader_test(shader_gfd_test tests/shader_gfd_test.cpp)
add_shader_test(shader_sharcfb_test tests/shader_sharcfb_test.cpp)
add_shader_test(shader_walk_test tests/shader_walk_test.cpp)
add_shader_test(shader_identity_test tests/shader_identity_test.cpp)
add_shader_test(shader_corpus_test tests/shader_corpus_test.cpp)
add_shader_test(shader_corpus_gate_test tests/shader_corpus_gate_test.cpp)
add_shader_test(shader_translate_test tests/shader_translate_test.cpp)
add_shader_test(shader_pack_build_test tests/shader_pack_build_test.cpp)
