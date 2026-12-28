# Builds the crate that recompiled programs are made with, and writes the
# folders of its libraries into an argument file for rustc.
#
#   cmake -DCARGO=<cargo> -DFEATURES=<features> -DARGUMENTS=<file> -P build_title.cmake
#
# Cargo keeps every library in a folder of its own, and only it knows which.
set(command "${CARGO}" build --release --package nl-title --lib
    --message-format=json-render-diagnostics)
if(FEATURES)
    list(APPEND command --features "${FEATURES}")
endif()
execute_process(COMMAND ${command}
    OUTPUT_VARIABLE messages
    COMMAND_ERROR_IS_FATAL ANY)

string(REGEX MATCHALL "\"[^\"]+\\.(rlib|rmeta|dll)\"" files "${messages}")
set(folders)
foreach(file IN LISTS files)
    string(REPLACE "\"" "" file "${file}")
    string(REPLACE "\\\\" "/" file "${file}")
    get_filename_component(folder "${file}" DIRECTORY)
    list(APPEND folders "${folder}")
endforeach()
list(REMOVE_DUPLICATES folders)
list(SORT folders)
set(arguments)
foreach(folder IN LISTS folders)
    string(APPEND arguments "-L\ndependency=${folder}\n")
endforeach()
# Left as it is when nothing moved, so that nothing is built again for it.
file(CONFIGURE OUTPUT "${ARGUMENTS}" CONTENT "${arguments}" @ONLY)
