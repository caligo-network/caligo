PATH="$(printf '%s' "$PATH" | /usr/bin/tr ':' '\n' | /usr/bin/awk -v home="$HOME" '
  index($0, "/home/linuxbrew/") == 1 { next }
  $0 == home "/.local/share/caligo-tools/bin" || $0 == home "/.local/opt/tamarin" || $0 == home "/.opam/caligo/bin" { next }
  $0 != ""' | /usr/bin/paste -sd: -)"
export PATH="$HOME/.local/share/caligo-tools/bin:$PATH:$HOME/.local/opt/tamarin:$HOME/.opam/caligo/bin"
export PKG_CONFIG=/usr/bin/pkg-config
export CMAKE_IGNORE_PREFIX_PATH=/home/linuxbrew/.linuxbrew
export CARGO_HOME="$HOME/.cache/caligo-cargo-home"
export CARGO_NET_OFFLINE=true
export TZ=UTC
export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
