#!/bin/sh
# Builds wikirs in release mode and installs it.
#
#   scripts/install.sh               # binary in ~/.local/bin, config in ~/.config/wikirs
#   scripts/install.sh --bin-dir DIR # install the binary somewhere else
#   scripts/install.sh --headless    # CLI only: no MCP, HTTP, TUI or GUI (and no tokio)
#   scripts/install.sh --app         # macOS: also install wikirs.app in ~/Applications
#   scripts/install.sh --app-dir DIR # the same, somewhere else (e.g. /Applications)
#   scripts/install.sh --uninstall   # remove the binary (config is left alone);
#                                    # with --app or --app-dir, wikirs.app too
#
# The config dir is the one wikirs reads: $XDG_CONFIG_HOME/wikirs if that's
# set, else ~/.config/wikirs. A starter config.toml is written only if none
# exists, and it's never overwritten. Wikis themselves are never touched.
set -eu

bin_dir="${HOME}/.local/bin"
features=""
app=false
app_dir="${HOME}/Applications"
uninstall=false

usage() {
    sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
    case "$1" in
        --bin-dir)
            [ $# -ge 2 ] || { echo "error: --bin-dir needs a directory" >&2; exit 2; }
            bin_dir="$2"
            shift 2
            ;;
        --app) app=true; shift ;;
        --app-dir)
            [ $# -ge 2 ] || { echo "error: --app-dir needs a directory" >&2; exit 2; }
            app=true
            app_dir="$2"
            shift 2
            ;;
        --headless) features="--no-default-features"; shift ;;
        --uninstall) uninstall=true; shift ;;
        -h | --help) usage; exit 0 ;;
        *) echo "error: unknown option '$1' (try --help)" >&2; exit 2 ;;
    esac
done

if [ "$app" = true ]; then
    [ "$(uname -s)" = Darwin ] || { echo "error: --app is for macOS only" >&2; exit 2; }
    [ -z "$features" ] || { echo "error: --app needs the GUI, which --headless leaves out" >&2; exit 2; }
fi
app_target="${app_dir}/wikirs.app"
bundle_id="io.github.saqib-trywe.wikirs"

# Never replace or remove some other app that happens to have the name.
check_app_target() {
    [ -e "$app_target" ] || return 0
    found="$(plutil -extract CFBundleIdentifier raw "${app_target}/Contents/Info.plist" 2>/dev/null || true)"
    [ "$found" = "$bundle_id" ] || {
        echo "error: ${app_target} is not this app; move it away or use --app-dir" >&2
        exit 1
    }
}
if [ "$app" = true ]; then check_app_target; fi

case "${XDG_CONFIG_HOME:-}" in
    /*) config_dir="${XDG_CONFIG_HOME}/wikirs" ;;
    *) config_dir="${HOME}/.config/wikirs" ;; # wikirs ignores a relative XDG_CONFIG_HOME too
esac
target="${bin_dir}/wikirs"

if [ "$uninstall" = true ]; then
    if [ -e "$target" ]; then
        rm -f "$target"
        echo "removed ${target}"
    else
        echo "nothing to remove at ${target}"
    fi
    if [ "$app" = true ] && [ -e "$app_target" ]; then
        rm -rf "$app_target"
        echo "removed ${app_target}"
    fi
    echo "config left in ${config_dir}"
    exit 0
fi

command -v cargo >/dev/null 2>&1 || {
    echo "error: cargo not found: install Rust from https://rustup.rs" >&2
    exit 1
}

repo="$(cd "$(dirname "$0")/.." && pwd)"
echo "building wikirs (release${features:+, headless})..."
# shellcheck disable=SC2086 # $features is empty or one flag
cargo build --release --locked --manifest-path "${repo}/Cargo.toml" $features

mkdir -p "$bin_dir"
# Copy then rename, so a running wikirs is never overwritten in place (macOS
# kills a signed binary whose file changes under it).
tmp="${bin_dir}/.wikirs.install.$$"
cp "${repo}/target/release/wikirs" "$tmp"
chmod 755 "$tmp"
mv -f "$tmp" "$target"
echo "installed ${target} ($("$target" --version))"

if [ "$app" = true ]; then
    mkdir -p "$app_dir"
    # Built beside its destination, then renamed into place.
    staging="$(mktemp -d "${app_dir}/.wikirs.install.XXXXXX")"
    trap 'rm -rf "$staging"' EXIT
    contents="${staging}/wikirs.app/Contents"
    mkdir -p "${contents}/MacOS" "${contents}/Resources"
    cp "${repo}/target/release/wikirs" "${contents}/MacOS/wikirs"
    cp "${repo}/assets/macos/wikirs.icns" "${contents}/Resources/wikirs.icns"
    version="$("$target" --version | awk '{print $NF}')"
    minos="$(otool -l "${contents}/MacOS/wikirs" | awk '$1 == "minos" {print $2; exit}')"
    sed -e "s/@VERSION@/${version}/" -e "s/@MINOS@/${minos:-11.0}/" \
        "${repo}/assets/macos/Info.plist" >"${contents}/Info.plist"
    plutil -lint -s "${contents}/Info.plist"
    # Ad hoc: enough for the Mac that built it. Giving the app to others needs
    # a Developer ID signature and notarization.
    codesign --force --sign - "${staging}/wikirs.app"
    chmod 755 "${staging}/wikirs.app"
    if [ -e "$app_target" ]; then mv "$app_target" "${staging}/old.app"; fi
    mv "${staging}/wikirs.app" "$app_target"
    echo "installed ${app_target}"
fi

mkdir -p "$config_dir"
if [ ! -e "${config_dir}/config.toml" ]; then
    cat >"${config_dir}/config.toml" <<'EOF'
# wikirs user config (docs/spec/wiki-selection.md).
#
# The Wiki to use when no --wiki is given, WIKIRS_WIKI is unset and the
# current directory isn't inside one:
# default_wiki = "notes"
#
# Named Wikis, so `--wiki notes` works on every machine whatever the path:
# [wikis]
# notes = "~/notes"
EOF
    echo "wrote ${config_dir}/config.toml"
else
    echo "kept ${config_dir}/config.toml"
fi

case ":${PATH}:" in
    *":${bin_dir}:"*) ;;
    *) echo "note: ${bin_dir} is not on your PATH; add it to use 'wikirs' directly" ;;
esac
