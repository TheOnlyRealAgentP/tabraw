vcpkg_download_distfile(ARCHIVE
    URLS "https://github.com/nzjrs/osm-gps-map/releases/download/${VERSION}/osm-gps-map-${VERSION}.tar.gz"
    FILENAME "osm-gps-map-${VERSION}.tar.gz"
    SHA512 35eb09c82984e927553d4873032f8b227ec2f1f3043412d15b2e1788f4d0c51958ee3d625d86b01c192e31a2c01dfb9e1a592c5b6856d66e711ee97cbadf6026
)
vcpkg_extract_source_archive(SOURCE_PATH ARCHIVE "${ARCHIVE}")
file(COPY "${CURRENT_PORT_DIR}/CMakeLists.txt" DESTINATION "${SOURCE_PATH}")
vcpkg_find_acquire_program(PKGCONFIG)
vcpkg_cmake_configure(SOURCE_PATH "${SOURCE_PATH}" OPTIONS "-DPKG_CONFIG_EXECUTABLE=${PKGCONFIG}" "-DVERSION=${VERSION}")
vcpkg_cmake_install()
vcpkg_fixup_pkgconfig()
file(REMOVE_RECURSE "${CURRENT_PACKAGES_DIR}/debug/include")
vcpkg_install_copyright(FILE_LIST "${SOURCE_PATH}/COPYING")
