# Folders and tools for the other scripts. Put your own values into local.env next to the README, which git ignores.
repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd); . "$repo/versions.env"; [ -f "$repo/local.env" ] && . "$repo/local.env"
work=${DT_WORK:-$repo/work}; src=${DT_SRC:-$work/darktable}; vcpkg=${VCPKG_ROOT:-$work/vcpkg}
export ANDROID_HOME=${ANDROID_HOME:-$HOME/Android/Sdk}; export ANDROID_NDK_HOME=${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/$NDK}
export PATH=${DT_TOOLS:+$DT_TOOLS:}$PATH:$ANDROID_HOME/platform-tools:$HOME/.cargo/bin; unset CONDA_PREFIX
A="adb -s ${SERIAL:-emulator-5554}"; P=io.github.theonlyrealagentp.tabraw
