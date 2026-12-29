# Le studio. Normalement lancé par ../build.sh, qui prépare aussi les modèles de patchs.
cmake_minimum_required(VERSION 3.21)
file(READ ${CMAKE_CURRENT_SOURCE_DIR}/../Cargo.toml cargo_toml)
string(REGEX MATCH "version = \"([0-9.]+)\"" _ "${cargo_toml}")
project(rustine VERSION ${CMAKE_MATCH_1} LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(NOT CMAKE_BUILD_TYPE)
    set(CMAKE_BUILD_TYPE Release)
endif()

find_package(Qt6 6.5 REQUIRED COMPONENTS Widgets Svg Test)
find_package(Threads REQUIRED)
qt_standard_project_setup()

# Le moteur, en Rust : une bibliothèque statique ; cargo sait seul ce qui a changé.
get_filename_component(root ${CMAKE_CURRENT_SOURCE_DIR}/.. ABSOLUTE)
find_program(CARGO cargo REQUIRED)
set(engine ${root}/target/release/librustine.a)
set(cargo_target)
if(WIN32)
    set(engine ${root}/target/x86_64-pc-windows-gnullvm/release/librustine.a)
    set(cargo_target --target x86_64-pc-windows-gnullvm)
endif()
add_custom_target(engine
    COMMAND ${CARGO} build --release --locked --quiet -p rustine ${cargo_target}
    WORKING_DIRECTORY ${root}
    BYPRODUCTS ${engine}
    USES_TERMINAL)

qt_add_library(studio STATIC
    src/bridge.h
    src/studio.cpp src/studio.h
    src/theme.cpp src/theme.h
    src/ask.cpp src/ask.h
    src/fields.cpp src/fields.h
    src/forms.cpp src/forms.h
    src/tools.cpp src/tools.h
    src/preview.cpp src/preview.h
    src/script.cpp src/script.h
    src/look.cpp src/look.h
    src/lookdialogs.cpp src/lookdialogs.h
    src/output.cpp src/output.h
    src/dialogs.cpp src/dialogs.h
    src/mainwindow.cpp src/mainwindow.h)
add_dependencies(studio engine)
target_include_directories(studio PUBLIC src)
target_compile_options(studio PRIVATE -Wall -Wextra)
target_link_libraries(studio PUBLIC Qt6::Widgets Qt6::Svg ${engine} Threads::Threads ${CMAKE_DL_LIBS})
if(WIN32)
    target_link_libraries(studio PUBLIC ws2_32 userenv ntdll bcrypt advapi32 ole32 oleaut32 winmm uuid propsys)
elseif(UNIX)
    target_link_libraries(studio PUBLIC asound m)
endif()

set(pictures ${root}/crates/rustine/resources)
qt_add_resources(studio images PREFIX / BASE ${pictures} FILES
    ${pictures}/icon.png ${pictures}/logo.png ${pictures}/trash.png
    ${pictures}/studio-home.svg ${pictures}/studio-new.svg ${pictures}/studio-open.svg ${pictures}/studio-save.svg)
qt_add_resources(studio tick PREFIX / BASE resources FILES resources/tick.svg)

qt_add_executable(rustine WIN32 src/main.cpp)
target_link_libraries(rustine PRIVATE studio)
if(WIN32)
    enable_language(RC)
    target_sources(rustine PRIVATE ${pictures}/rustine.rc)
endif()

enable_testing()
qt_add_executable(studio-tests tests/studio.cpp)
target_link_libraries(studio-tests PRIVATE studio Qt6::Test)
add_test(NAME studio COMMAND studio-tests)
set_tests_properties(studio PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
