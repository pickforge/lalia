#!/usr/bin/env sh
# Installs Pickforge Lalia as a systemd user service, downloads the Whisper model once, and starts
# it. By default it installs the latest release. With --from-source it builds this checkout.
# Keeps `pickscribe` working as a symlink alias and `pickscribe.service` as a unit alias.
# Never uses sudo and never moves or deletes existing user data in ~/.config/pickscribe or
# ~/.local/share/pickscribe.
#
#   curl -fsSL https://pickforge.dev/lalia/install.sh | sh
#   scripts/install.sh [--from-source] [--version X.Y.Z]
set -eu

die() { echo "lalia: $*" >&2; exit 1; }
need() { for tool in "$@"; do command -v "$tool" >/dev/null 2>&1 || die "missing $tool"; done; }
refuse() { die "refusing to replace $1; check the existing installation"; }

parse_options() {
  from_source=false
  version=${LALIA_VERSION:-${PICKSCRIBE_VERSION:-}}
  while [ $# -gt 0 ]; do
    case $1 in
      --from-source) from_source=true ;;
      --version)
        [ $# -ge 2 ] || { echo "lalia: --version needs a value" >&2; exit 2; }
        version=$2
        shift
        ;;
      --version=*) version=${1#--version=} ;;
      -h | --help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
      *) echo "lalia: unknown option $1" >&2; exit 2 ;;
    esac
    shift
  done
}

check_system() {
  [ "$(uname -s)" = Linux ] || die "Lalia desktop requires Linux, Wayland and systemd"
  need curl sha256sum systemctl wl-copy wtype flock
  for path in "$bin_dir" "$config_dir" "$model"; do
    case $path in /*) ;; *) die "expected an absolute path: $path" ;; esac
  done
  for dir in "$config_dir/systemd" "$unit_dir"; do
    [ ! -L "$dir" ] || die "refusing to install through a symlink: $dir"
  done
  if ! id -nG | tr ' ' '\n' | grep -qx input; then
    echo "lalia: the Right Alt shortcut needs the input group:" >&2
    echo "  sudo usermod -aG input \"\$USER\"  (then log out and back in)" >&2
  fi
}

build_source() {
  repo=$(cd "$(dirname "$0")/.." && pwd)
  [ -f "$repo/Cargo.toml" ] || die "--from-source runs from a checkout: git clone $repo_url"
  need cargo
  cargo build --release --locked --manifest-path "$repo/Cargo.toml"
  src=$work/$target_name
  mkdir -p "$src/omarchy"
  cp "${CARGO_TARGET_DIR:-$repo/target}/release/lalia" "$src/"
  cp "$repo/packaging/lalia.service" "$src/"
  cp "$repo/omarchy/manifest.json" "$repo/omarchy/Panel.qml" "$src/omarchy/"
}

download_manifest() {
  if command -v minisign >/dev/null 2>&1; then
    verify_tool=minisign
  elif command -v rsign >/dev/null 2>&1; then
    verify_tool=rsign
  else
    die "missing minisign (required to verify release signatures); install minisign or use --from-source"
  fi
  if [ -n "$version" ]; then
    base=$repo_url/releases/download/v${version#v}
  else
    base=$repo_url/releases/latest/download
  fi
  echo "lalia: downloading ${version:-the latest release}"
  curl -fsSL -o "$work/update.json" "$base/update.json"
  curl -fsSL -o "$work/update.json.minisig" "$base/update.json.minisig"
  if [ "$verify_tool" = minisign ]; then
    minisign -Vm "$work/update.json" -P "$update_pubkey" >/dev/null 2>&1 \
      || die "the release manifest signature does not match"
  else
    rsign verify "$work/update.json" -x "$work/update.json.minisig" -P "$update_pubkey" >/dev/null 2>&1 \
      || die "the release manifest signature does not match"
  fi
}

download_release() {
  [ "$(uname -sm)" = "Linux x86_64" ] || die "release builds are for x86_64 Linux; use --from-source"
  for flag in avx2 fma f16c; do
    grep -qw "$flag" /proc/cpuinfo || die "release builds need AVX2, FMA and F16C; use --from-source"
  done
  need tar xz
  download_manifest
  expected=$(awk -v asset="\"$target_name.tar.xz\"" '
    index($0, asset) { in_asset = 1; next }
    in_asset && match($0, /"sha256"[[:space:]]*:[[:space:]]*"[0-9a-fA-F]+"/) {
      val = substr($0, RSTART, RLENGTH)
      sub(/.*"sha256"[[:space:]]*:[[:space:]]*"/, "", val)
      sub(/"$/, "", val)
      print val
      exit
    }
    in_asset && /\}/ { in_asset = 0 }
  ' "$work/update.json")
  [ "${#expected}" -eq 64 ] \
    || die "the signed release manifest has no SHA-256 for $target_name.tar.xz"
  curl -fsSL -o "$work/$target_name.tar.xz" "$base/$target_name.tar.xz"
  printf '%s  %s\n' "$expected" "$work/$target_name.tar.xz" | sha256sum --check --quiet - \
    || die "the download does not match the signed SHA-256"
  tar -xJf "$work/$target_name.tar.xz" -C "$work"
  src=$work/$target_name
  [ -x "$src/lalia" ] || die "the release archive has no lalia binary"
  missing=$(ldd "$src/lalia" | awk '/not found/ {print $1}' || true)
  [ -z "$missing" ] || die "missing system libraries: $missing. Install gtk4, gtk4-layer-shell, and vulkan-icd-loader, or use --from-source"
  "$src/lalia" --version >/dev/null 2>&1 || die "the release build does not run on this system; use --from-source"
}

# Self-updates leave the old unit on disk. Match the exact v0.3 and v0.4 templates
# independently of the new package, after checking their executable path.
historical_unit() {
  case $2 in
    pickscribe) digest=f89465ffd86298930ed4cc19d332efc2bd4b6fbf06158fb15e8dc5af1953ccf4 ;;
    lalia) digest=90f4a99bf198f1ea7b69fbd968644ecf25eb803a042a91376fb00fdd04a6fe11 ;;
  esac
  awk -v command="ExecStart=$bin_dir/$2" '
    $0 == command { $0 = "ExecStart=@BIN@"; matched = 1 }
    { print }
    END { if (!matched) exit 1 }
  ' "$1" > "$work/template" || return 1
  printf '%s  %s\n' "$digest" "$work/template" | sha256sum --check --quiet - 2>/dev/null
}

prepare_installation() {
  # Only touch a previous installation if its unit matches the installer template.
  mkdir -p "$bin_dir" "$unit_dir"
  bin_dir=$(cd "$bin_dir" && pwd -P)
  unit_dir=$(cd "$unit_dir" && pwd -P)
  case $bin_dir in *[!a-zA-Z0-9/_.+@-]*) die "unsupported characters in binary path: $bin_dir" ;; esac
  exec 9<"$bin_dir"
  flock -n 9 || die "another installation change is in progress"
  unit=$unit_dir/lalia.service
  legacy=$unit_dir/pickscribe.service
  sed "s|@BIN@|$bin_dir/lalia|" "$src/lalia.service" > "$work/unit"
  for path in "$unit" "$bin_dir/lalia" "$bin_dir/lalia.prev" "$bin_dir/pickscribe.prev"; do
    if [ -L "$path" ] || { [ -e "$path" ] && [ ! -f "$path" ]; }; then refuse "$path"; fi
  done
  if [ -f "$unit" ]; then
    cmp -s "$work/unit" "$unit" || historical_unit "$unit" lalia || refuse "$unit"
  elif [ -e "$bin_dir/lalia" ]; then
    # Recover only when the file is identical to the verified download or local build.
    cmp -s "$bin_dir/lalia" "$src/lalia" || die "no matching $unit for $bin_dir/lalia"
  fi
}

check_legacy_installation() {
  migrating=false
  if [ -L "$legacy" ]; then
    [ "$(readlink -f "$legacy")" = "$unit" ] || refuse "$legacy"
  elif [ -e "$legacy" ]; then
    [ -f "$legacy" ] || refuse "$legacy"
    historical_unit "$legacy" pickscribe || refuse "$legacy"
    migrating=true
  fi
  if [ -L "$bin_dir/pickscribe" ]; then
    [ "$(readlink -f "$bin_dir/pickscribe")" = "$bin_dir/lalia" ] || refuse "$bin_dir/pickscribe"
  elif [ -e "$bin_dir/pickscribe" ]; then
    $migrating || refuse "$bin_dir/pickscribe"
    [ -f "$bin_dir/pickscribe" ] || refuse "$bin_dir/pickscribe"
  fi
}

check_services() {
  for service in lalia.service pickscribe.service; do
    loaded=$(systemctl --user show --property=FragmentPath --value "$service") || die "cannot query the user service manager"
    [ -n "$loaded" ] || continue
    loaded=$(readlink -f "$loaded") || refuse "$loaded"
    if [ "$loaded" != "$unit" ] && [ "$loaded" != "$unit_dir/$service" ]; then
      refuse "$loaded"
    fi
  done
}

install_model() {
  if [ ! -f "$model" ]; then
    [ ! -e "$model" ] && [ ! -L "$model" ] || refuse "$model"
    mkdir -p "$(dirname "$model")"
    part=$(mktemp "$model.XXXXXXXX")
    curl -fL --progress-bar -o "$part" "$model_url"
    printf '%s  %s\n' "$model_sha256" "$part" | sha256sum --check --quiet -
    mv -T "$part" "$model"
  fi
}

install_program() {
  stage=$(mktemp -d "$bin_dir/.lalia.XXXXXXXX")
  install -m 755 "$src/lalia" "$stage/lalia"
  ln -s lalia "$stage/pickscribe"
  staged_unit=$(mktemp "$unit_dir/.lalia.XXXXXXXX")
  install -T -m 644 "$work/unit" "$staged_unit"
  if [ -f "$bin_dir/lalia" ] && ! cmp -s "$bin_dir/lalia" "$src/lalia"; then
    cp -p "$bin_dir/lalia" "$stage/previous"
    mv -T "$stage/previous" "$bin_dir/lalia.prev"
  fi
  if [ -f "$bin_dir/pickscribe" ] && [ ! -L "$bin_dir/pickscribe" ] && [ ! -e "$bin_dir/pickscribe.prev" ]; then
    cp -p "$bin_dir/pickscribe" "$stage/legacy"
    mv -T "$stage/legacy" "$bin_dir/pickscribe.prev"
  fi
  if $migrating; then
    systemctl --user disable --now pickscribe.service
    historical_unit "$legacy" pickscribe || refuse "$legacy"
  fi
  mv -T "$staged_unit" "$unit"
  mv -T "$stage/lalia" "$bin_dir/lalia"
  mv -T "$stage/pickscribe" "$bin_dir/pickscribe"
  if $migrating; then rm -f "$legacy"; fi
}

# Keep legacy bar placements. Never write through links into other plugins.
widget() {
  mkdir -p "$1"
  for name in manifest.json Panel.qml; do
    [ ! -L "$1/$name" ] || continue
    widget_file=$(mktemp "$1/.$name.XXXXXXXX")
    sed "s/pickforge\\.lalia/$2/g" "$src/omarchy/$name" > "$widget_file"
    chmod 644 "$widget_file"
    mv -T "$widget_file" "$1/$name"
    widget_file=''
  done
}

install_widgets() {
  for dir in "$config_dir/omarchy" "$config_dir/omarchy/plugins" "$plugin_dir" "$legacy_plugin_dir"; do
    if [ -L "$dir" ]; then
      echo "lalia: skipping linked widget directory $dir" >&2
      return
    fi
  done
  if command -v omarchy-shell >/dev/null 2>&1 || [ -d "$config_dir/omarchy" ]; then
    if [ -d "$legacy_plugin_dir" ]; then
      widget "$legacy_plugin_dir" pickforge.pickscribe
    fi
    if [ -d "$plugin_dir" ] || [ ! -d "$legacy_plugin_dir" ]; then
      widget "$plugin_dir" pickforge.lalia
    fi
  fi
}

cleanup() {
  rm -rf "$work"
  if [ -n "$stage" ]; then rm -rf "$stage"; fi
  if [ -n "$part" ]; then rm -f "$part"; fi
  if [ -n "$staged_unit" ]; then rm -f "$staged_unit"; fi
  if [ -n "$widget_file" ]; then rm -f "$widget_file"; fi
}

# Everything runs from main, so `curl | sh` never runs a script cut off mid-download.
main() {
  repo_url=https://github.com/pickforge/lalia
  target_name=lalia-x86_64-unknown-linux-gnu
  update_pubkey=RWSRmtBvYkZmFJvRqSVURXOJbeH8FGSyIULZ3mftkTt7AkFRVWVjMwDA
  bin_dir=${LALIA_BIN_DIR:-${PICKSCRIBE_BIN_DIR:-$HOME/.local/bin}}
  config_dir=${XDG_CONFIG_HOME:-$HOME/.config}
  unit_dir=$config_dir/systemd/user
  plugin_dir=$config_dir/omarchy/plugins/pickforge.lalia
  legacy_plugin_dir=$config_dir/omarchy/plugins/pickforge.pickscribe
  # Keep existing local data path untouched so user models/config/history never move silently.
  model=${XDG_DATA_HOME:-$HOME/.local/share}/pickscribe/models/ggml-large-v3-turbo.bin
  model_url=https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin
  model_sha256=1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69

  parse_options "$@"
  check_system
  work=$(mktemp -d)
  stage='' part='' staged_unit='' widget_file=''
  trap cleanup EXIT
  trap 'exit 1' HUP INT TERM

  if $from_source; then
    build_source
  else
    download_release
  fi
  prepare_installation
  check_legacy_installation
  check_services
  install_model
  install_program

  systemctl --user daemon-reload
  systemctl --user enable lalia.service >/dev/null
  systemctl --user restart lalia.service
  # A widget error must not leave a migrated service stopped.
  install_widgets
  echo "Pickforge Lalia is running. Tap Right Alt, speak, and tap it again."
}

main "$@"
