vcpkg_download_distfile(ARCHIVE
    URLS "https://potrace.sourceforge.net/download/${VERSION}/potrace-${VERSION}.tar.gz"
    FILENAME "potrace-${VERSION}.tar.gz"
    SHA512 10d85ed3fada80951223c65e923b5e6ee3e76e071575971d5b09b996b477ec5ff2403e0337c44963c6b441cc3ba6c4f7009541124a25c16b7721fdebd1f774b9
)
vcpkg_extract_source_archive(SOURCE_PATH ARCHIVE "${ARCHIVE}")
# Only the library is needed: three C files and one header.
file(WRITE "${SOURCE_PATH}/CMakeLists.txt" "cmake_minimum_required(VERSION 3.20)
project(potrace C)
add_library(potrace src/curve.c src/trace.c src/decompose.c src/potracelib.c)
target_compile_definitions(potrace PRIVATE VERSION=\"${VERSION}\" HAVE_INTTYPES_H=1 HAVE_STDINT_H=1)
if(NOT WIN32)
  target_link_libraries(potrace PRIVATE m)
endif()
install(TARGETS potrace)
install(FILES src/potracelib.h TYPE INCLUDE)
")
vcpkg_cmake_configure(SOURCE_PATH "${SOURCE_PATH}")
vcpkg_cmake_install()
file(REMOVE_RECURSE "${CURRENT_PACKAGES_DIR}/debug/include")
vcpkg_install_copyright(FILE_LIST "${SOURCE_PATH}/COPYING")
