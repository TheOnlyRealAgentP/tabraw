# 64-bit Android, release only, shared libraries.
set(VCPKG_TARGET_ARCHITECTURE arm64)
set(VCPKG_CRT_LINKAGE dynamic)
set(VCPKG_LIBRARY_LINKAGE dynamic)
if(PORT MATCHES "^(expat)$")
    set(VCPKG_LIBRARY_LINKAGE static)
endif()
set(VCPKG_CMAKE_SYSTEM_NAME Android)
set(VCPKG_CMAKE_SYSTEM_VERSION 31)
set(VCPKG_BUILD_TYPE release)
set(VCPKG_MAKE_BUILD_TRIPLET "--host=aarch64-linux-android")
set(VCPKG_CMAKE_CONFIGURE_OPTIONS -DANDROID_ABI=arm64-v8a -DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON)
set(VCPKG_C_FLAGS "-fstack-protector-strong -ffp-contract=off")
set(VCPKG_CXX_FLAGS "-fstack-protector-strong -ffp-contract=off")
# Google Play requires 16 KB page alignment.
set(VCPKG_LINKER_FLAGS "-Wl,-z,max-page-size=16384")
# GTK talks Wayland to the display server inside the app.
set(X_VCPKG_FORCE_VCPKG_WAYLAND_LIBRARIES ON)
# Android's own iconv() never returns for text with a NUL in it, which is how libintl translates, and knows few encodings.
set(X_VCPKG_BUILD_GNU_LIBICONV 1)
