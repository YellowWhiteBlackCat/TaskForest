#!/usr/bin/env bash
# Build the TaskForest-T (TUI terminal frontend) .deb package.
#
# Unlike graphical desktop packages, the TUI package (taskforest-t)
# requires zero graphical stack dependencies (no Wayland, Vulkan, or
# fontconfig; X11 is not supported across TaskForest) and is statically
# linked against musl libc: zero runtime library dependencies on any host
# distro. It ships the terminal system monitor binary /usr/bin/taskforest-nt
# alongside its license notices and documentation.
#
# Zero X11 packages, zero X11 dependencies.
#
# Usage:
#   packaging/debian/build-deb-tui.sh [BINARY_OR_STAGED_TREE] [VERSION] [OUTPUT_DEB] [DEB_ARCH]
#   packaging/debian/build-deb-tui.sh VERSION OUTPUT_DEB [DEB_ARCH]
#   packaging/debian/build-deb-tui.sh
#   packaging/debian/build-deb-tui.sh --stage-only STAGE_DIR [BINARY]
set -euo pipefail
export LC_ALL=C

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd "$script_dir/../.." && pwd)
mkdir -p "$repo/.tmp"

stage_only=""
if [[ $# -ge 2 && "$1" == "--stage-only" ]]; then
    stage_only="$2"
    shift 2
fi

target_src=""
version=""
output=""
deb_arch=""

if [[ $# -eq 0 ]]; then
    : # all inferred below
elif [[ $# -eq 1 ]]; then
    if [[ -e "$1" ]]; then
        target_src="$1"
    else
        version="$1"
    fi
elif [[ $# -eq 2 ]]; then
    if [[ -e "$1" ]]; then
        target_src="$1"
        version="$2"
    else
        version="$1"
        output="$2"
    fi
elif [[ $# -eq 3 ]]; then
    if [[ "$2" =~ \.deb$ && ( "$3" =~ ^(amd64|arm64|x64|x86_64|aarch64)$ ) ]]; then
        version="$1"
        output="$2"
        deb_arch="$3"
    elif [[ -e "$1" ]]; then
        target_src="$1"
        version="$2"
        output="$3"
    else
        version="$1"
        output="$2"
        deb_arch="$3"
    fi
elif [[ $# -eq 4 ]]; then
    target_src="$1"
    version="$2"
    output="$3"
    deb_arch="$4"
else
    echo "usage: $0 [BINARY_OR_STAGED_TREE] [VERSION] [OUTPUT_DEB] [DEB_ARCH]" >&2
    exit 2
fi

if [[ -z "$version" ]]; then
    version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$repo/Cargo.toml" | head -n1)
    if [[ -z "$version" ]]; then
        echo "build-deb-tui: unable to infer version from Cargo.toml" >&2
        exit 1
    fi
fi

# Debian sorts a plain revision above the no-revision upstream version, so a
# Cargo prerelease like 0.1.0-rc5 becomes 0.1.0~rc5.
deb_version=${version//'-'/'~'}

if [[ -z "$deb_arch" ]]; then
    case "$(uname -m)" in
        x86_64|amd64) deb_arch="amd64" ;;
        aarch64|arm64) deb_arch="arm64" ;;
        *) deb_arch="amd64" ;;
    esac
fi

case "$deb_arch" in
    amd64|x64|x86_64) deb_arch="amd64" ;;
    arm64|aarch64) deb_arch="arm64" ;;
    *) echo "build-deb-tui: unsupported Debian architecture '$deb_arch'" >&2; exit 1 ;;
esac

# The TUI is pure Rust and ships as a static musl binary: zero runtime library
# dependencies on any host distro (a gnu build would couple the package to the
# build machine's glibc version).
case "$(uname -m)" in
    x86_64) musl_target="x86_64-unknown-linux-musl" ;;
    aarch64) musl_target="aarch64-unknown-linux-musl" ;;
    *) echo "build-deb-tui: unsupported musl host '$(uname -m)'" >&2; exit 1 ;;
esac

arch_label="x64"
[[ "$deb_arch" == "arm64" ]] && arch_label="arm64"

if [[ -z "$output" ]]; then
    output="$repo/TaskForest-T-${version}-${arch_label}.deb"
fi

work=$(mktemp -d "$repo/.tmp/build-deb-tui.XXXXXX")
trap 'rm -rf "$work"' EXIT

if [[ -n "$target_src" && -d "$target_src/usr" ]]; then
    cp -a "$target_src/usr" "$work/usr"

    # taskforest-common is the single DEB owner of the shared hicolor icon
    # set. A caller-supplied staged tree may carry the PKGBUILD-derived assets
    # for the monolithic Arch package, so remove exactly the destinations the
    # manifest attributes to the common data package before packaging the TUI
    # product (which declares no dependency on the data package). The manifest
    # is the authority; no hand-maintained path list lives here.
    manifest="$repo/docs/system-install-manifest.tsv"
    [[ -f "$manifest" ]] || { echo "build-deb-tui: missing $manifest" >&2; exit 1; }
    while IFS= read -r destination; do
        [[ "$destination" == /usr/* ]] || continue
        rm -f "$work$destination"
        rmdir -p --ignore-fail-on-non-empty "$(dirname "$work$destination")" \
            2>/dev/null || true
    done < <(awk -F'\t' -v provider="packaging/debian/build-deb-common.sh" \
        'NR > 1 && index($7, provider) { print $4 }' "$manifest")
else
    bin=""
    if [[ -n "$target_src" && -f "$target_src" ]]; then
        bin="$target_src"
    elif [[ -n "${TASKFOREST_T_BIN:-}" && -f "$TASKFOREST_T_BIN" ]]; then
        bin="$TASKFOREST_T_BIN"
    elif [[ -f "$repo/target/$musl_target/release/taskforest-nt" ]]; then
        bin="$repo/target/$musl_target/release/taskforest-nt"
    fi

    if [[ -z "$bin" || ! -f "$bin" ]]; then
        echo "build-deb-tui: release binary not found; building taskforest-nt (musl static)..."
        rustup target add "$musl_target"

        # The release matrix uses native amd64/arm64 runners. Debian's
        # musl-tools package exposes the native wrapper as musl-gcc, while
        # cc-rs and rustc otherwise look for a target-prefixed compiler such as
        # aarch64-linux-musl-gcc. Wire both consumers to the native wrapper so
        # the static TUI build is deterministic on either runner.
        target_env="${musl_target//-/_}"
        target_env_upper="${target_env^^}"
        cc_var="CC_${target_env}"
        linker_var="CARGO_TARGET_${target_env_upper}_LINKER"
        native_musl_cc=""
        musl_prefix="${musl_target%%-unknown-linux-musl}"
        prefixed_musl_cc="${musl_prefix}-linux-musl-gcc"
        if command -v "$prefixed_musl_cc" >/dev/null 2>&1; then
            native_musl_cc=$(command -v "$prefixed_musl_cc")
        elif command -v musl-gcc >/dev/null 2>&1; then
            native_musl_cc=$(command -v musl-gcc)
        fi
        if [[ -n "$native_musl_cc" && -z "${!cc_var:-}" ]]; then
            export "$cc_var=$native_musl_cc"
            if [[ -z "${!linker_var:-}" ]]; then
                export "$linker_var=$native_musl_cc"
            fi
        fi

        # mold's static-pie support is not a release gate; the musl link uses
        # the default linker instead of betting the artifact on it.
        RUSTFLAGS="${RUSTFLAGS:+${RUSTFLAGS/-C link-arg=-fuse-ld=mold/}}" \
            cargo build --locked --release -p taskmanager-nsh-tui --target "$musl_target" \
            -j "${CARGO_BUILD_JOBS:-4}" 2>/dev/null || \
        RUSTFLAGS="${RUSTFLAGS:+${RUSTFLAGS/-C link-arg=-fuse-ld=mold/}}" \
            cargo build --release -p taskmanager-nsh-tui --target "$musl_target" \
            -j "${CARGO_BUILD_JOBS:-4}"
        bin="$repo/target/$musl_target/release/taskforest-nt"
    fi

    if [[ ! -f "$bin" ]]; then
        echo "build-deb-tui: binary not found: $bin" >&2
        exit 1
    fi

    [[ -x "$bin" ]] || { echo "build-deb-tui: $bin is not executable" >&2; exit 1; }

    mkdir -p "$work/usr/bin" \
             "$work/usr/share/doc/taskforest-t" \
             "$work/usr/share/licenses/taskforest-t"

    install -m 755 "$bin" "$work/usr/bin/taskforest-nt"

    if command -v strip >/dev/null 2>&1; then
        strip --strip-unneeded "$work/usr/bin/taskforest-nt" 2>/dev/null || \
        strip -s "$work/usr/bin/taskforest-nt" 2>/dev/null || true
    fi

    # Ensure third-party notices exist
    if [[ ! -f "$repo/target/release/THIRD-PARTY-NOTICES.txt" ]] && [[ -f "$repo/scripts/gen_third_party_notices.py" ]]; then
        python3 "$repo/scripts/gen_third_party_notices.py" "$repo/target/release/THIRD-PARTY-NOTICES.txt" 2>/dev/null || true
    fi

    if [[ -f "$repo/LICENSE" ]]; then
        install -m 644 "$repo/LICENSE" "$work/usr/share/licenses/taskforest-t/LICENSE"
        install -m 644 "$repo/LICENSE" "$work/usr/share/doc/taskforest-t/copyright"
    fi
    if [[ -f "$repo/target/release/THIRD-PARTY-NOTICES.txt" ]]; then
        install -m 644 "$repo/target/release/THIRD-PARTY-NOTICES.txt" \
            "$work/usr/share/licenses/taskforest-t/THIRD-PARTY-NOTICES.txt"
    fi
    if [[ -f "$repo/crates/taskmanager-nsh-tui/README.md" ]]; then
        install -m 644 "$repo/crates/taskmanager-nsh-tui/README.md" "$work/usr/share/doc/taskforest-t/README.md"
    elif [[ -f "$repo/README.md" ]]; then
        install -m 644 "$repo/README.md" "$work/usr/share/doc/taskforest-t/README.md"
    fi
fi

# Normalize directory and file permissions.
chmod 755 "$work" "$work/usr"
find "$work/usr" -type d -exec chmod 755 {} +
find "$work/usr" -type f -exec chmod a+r {} +

if [[ -n "$stage_only" ]]; then
    mkdir -p "$stage_only"
    cp -a "$work/usr" "$stage_only/"
    echo "build-deb-tui: staged tree written to $stage_only/usr"
    exit 0
fi

# Installed-Size is measured in KiB over the data payload.
installed_size=$(du -sk --exclude=DEBIAN "$work/usr" | cut -f1)
mkdir -p "$work/DEBIAN"
chmod 755 "$work/DEBIAN"

control_src="$script_dir/control-tui"
[[ -f "$control_src" ]] || { echo "build-deb-tui: missing control template $control_src" >&2; exit 1; }

sed -e "s/__VERSION__/$deb_version/" \
    -e "s/__ARCH__/$deb_arch/" \
    -e "s/__INSTALLED_SIZE__/$installed_size/" \
    "$control_src" >"$work/DEBIAN/control"
chmod 644 "$work/DEBIAN/control"

mkdir -p "$(dirname "$output")"

if command -v dpkg-deb >/dev/null 2>&1; then
    dpkg-deb --root-owner-group --build "$work" "$output" >/dev/null
elif command -v ar >/dev/null 2>&1 && command -v tar >/dev/null 2>&1; then
    echo "2.0" > "$work/debian-binary"
    tar --numeric-owner --owner=0 --group=0 -czf "$work/control.tar.gz" -C "$work/DEBIAN" .
    tar --numeric-owner --owner=0 --group=0 -czf "$work/data.tar.gz" -C "$work" usr
    rm "$output" 2>/dev/null || true
    ar -qc "$output" "$work/debian-binary" "$work/control.tar.gz" "$work/data.tar.gz"
else
    echo "build-deb-tui: neither dpkg-deb nor ar/tar is available to create .deb package" >&2
    exit 1
fi

echo "build-deb-tui: $(basename "$output") ready ($(du -h "$output" | cut -f1))"
