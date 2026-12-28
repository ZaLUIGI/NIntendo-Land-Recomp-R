add_library(nwiiu_analyzer STATIC
    src/analysis.cpp
    src/game_config.cpp
    src/hash.cpp
    src/manifest.cpp
    src/rpx.cpp
)
set_target_properties(nwiiu_analyzer PROPERTIES POSITION_INDEPENDENT_CODE ON)
target_include_directories(nwiiu_analyzer PUBLIC include)
target_link_libraries(nwiiu_analyzer PUBLIC OpenSSL::Crypto ZLIB::ZLIB)

target_compile_options(nwiiu_analyzer PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall;-Wextra;-Wpedantic;-Werror>
)
