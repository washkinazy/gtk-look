set positional-arguments

fedora := env("SWATCH_FEDORA", "45")
cache_dir := "target/podman"
build_dir := if fedora == "rawhide" { cache_dir + "/rawhide/build" } else { cache_dir + "/build" }

build: (_cargo "build" "--release" "--locked")

install: build
    install -Dm755 "{{ build_dir }}/release/swatch" "$HOME/.local/bin/swatch"
    install -Dm644 swatch.desktop "${XDG_DATA_HOME:-$HOME/.local/share}/applications/swatch.desktop"
    install -Dm644 assets/swatch.png "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/512x512/apps/swatch.png"

uninstall:
    rm -f -- "$HOME/.local/bin/swatch" "${XDG_DATA_HOME:-$HOME/.local/share}/applications/swatch.desktop"
    rm -f -- "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/512x512/apps/swatch.png"

check: (_cargo "check" "--all-targets" "--locked")

test: (_cargo "test" "--locked")

run: (_cargo "build" "--locked")
    "./{{ build_dir }}/debug/swatch"

# Build the RPM from the current commit using the selected Fedora target.
rpm-check:
    #!/usr/bin/env bash
    set -euo pipefail
    image=$(just _image rpm)
    mkdir -p "{{ cache_dir }}/cargo" "{{ build_dir }}"
    rpm_dir=$(mktemp -d "$PWD/{{ cache_dir }}/rpm.XXXXXX")
    trap 'rm -rf -- "$rpm_dir"' EXIT
    mkdir "$rpm_dir/SOURCES"
    version=$(git show HEAD:VERSION)
    git show HEAD:packaging/swatch.spec > "$rpm_dir/swatch.spec"
    git archive --format=tar.gz --prefix="swatch-$version/" HEAD > "$rpm_dir/SOURCES/swatch-$version.tar.gz"
    podman run --rm --userns=keep-id \
        --volume "$PWD/{{ cache_dir }}/cargo:/cargo:rw,z" \
        --volume "$PWD/{{ build_dir }}:/build:rw,z" \
        --volume "$rpm_dir:/rpm:rw,z" \
        --env CARGO_HOME=/cargo \
        --env CARGO_TARGET_DIR=/build \
        "$image" rpmbuild -ba --define "_topdir /rpm" /rpm/swatch.spec

[private]
_cargo *args:
    #!/usr/bin/env bash
    set -euo pipefail
    image=$(just _image dev)
    mkdir -p "{{ cache_dir }}/cargo" "{{ build_dir }}"
    exec podman run --rm --userns=keep-id \
        --volume "$PWD:/workspace:ro,z" \
        --volume "$PWD/{{ cache_dir }}/cargo:/cargo:rw,z" \
        --volume "$PWD/{{ build_dir }}:/build:rw,z" \
        --workdir /workspace \
        --env CARGO_HOME=/cargo \
        --env CARGO_TARGET_DIR=/build \
        "$image" cargo "$@"

[private]
_image stage:
    #!/usr/bin/env bash
    set -euo pipefail
    options=()
    fedora=${SWATCH_FEDORA:-45}
    case "$fedora" in
        45) ;;
        rawhide)
            options+=(--pull=newer --build-arg FEDORA_IMAGE=registry.fedoraproject.org/fedora:rawhide)
            ;;
        *)
            printf 'Unknown SWATCH_FEDORA target %s. Use 45 or rawhide.\n' "$fedora" >&2
            exit 2
            ;;
    esac
    podman build --layers --quiet --target "$1" --tag "localhost/swatch-$1:fedora$fedora" "${options[@]}" .
