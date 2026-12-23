
BIN_NAME := "mykrut"

# the recipes; the application itself starts only when asked for (run, run-mock)
[private]
default:
    @just --list --unsorted

# fmt + clippy --fix + fmt (nightly fmt for import grouping)
[group('fix')]
fix:
    scripts/timed.sh fix cargo +nightly fmt
    scripts/timed.sh fix cargo clippy --fix --allow-dirty --allow-staged --all-features --all-targets
    scripts/timed.sh fix cargo +nightly fmt
    scripts/timed.sh fix cargo fmt

[group('fix')]
fixn:
    cargo +nightly fmt
    cargo +nightly clippy --fix --allow-dirty --allow-staged --all-features --all-targets
    cargo +nightly fmt
    cargo fmt

[group('run')]
run *ARGS:
    RUST_LOG="${RUST_LOG:-info,mykrut_app=debug,mykrut_core=debug}" cargo run --bin mykrut -- {{ARGS}}

[group('run')]
runr *ARGS:
    RUST_LOG="${RUST_LOG:-info,mykrut_app=debug,mykrut_core=debug}" cargo run --release --bin mykrut -- {{ARGS}}

# sandboxed run on generated sample data, touches nothing real
[group('misc')]
mock *ARGS:
    RUST_LOG="${RUST_LOG:-info,mykrut_app=debug,mykrut_core=debug}" cargo run --bin mykrut -- --mock {{ARGS}}

# the safe way to try the application: same as `mock`
[group('run')]
run-mock *ARGS:
    RUST_LOG="${RUST_LOG:-info,mykrut_app=debug,mykrut_core=debug}" cargo run --bin mykrut -- --mock {{ARGS}}

# one screen of the registry into tmp/ without a window: just shot grid, just shot grid light (default: list; an unknown id prints the catalog)
shot ID="list" THEME="dark":
    mkdir -p tmp/screens
    cargo run --quiet --bin mykrut -- --screen {{ID}} --screen-theme {{THEME}} --png tmp/screens/{{ID}}.png --tree tmp/screens/{{ID}}.json
    @echo tmp/screens/{{ID}}.png

# every screen of the registry into tmp/screens/THEME/
[group('misc')]
shots THEME="dark":
    cargo build --quiet --bin mykrut
    mkdir -p tmp/screens/{{THEME}}
    for id in $(grep -ho 'pub const [A-Z_]*: &str = "[a-z-]*"' app/src/screens*.rs | sed 's/.*"\(.*\)"/\1/'); do target/debug/mykrut --screen $id --screen-theme {{THEME}} --png tmp/screens/{{THEME}}/$id.png 2>/dev/null; done

# films of app/films/NAME.toml into tmp/films/NAME/ (docs/FILMS.md): just film tour, just film tour --film-check
[group('run')]
film NAME="tour" *ARGS:
    cargo build --quiet --bin mykrut
    RUST_LOG=error scripts/timed.sh film target/debug/mykrut --film app/films/{{NAME}}.toml {{ARGS}}

# every film of app/films, four at a time
[group('run')]
films:
    cargo build --quiet --bin mykrut
    ls app/films | sed 's/\.toml$//' | RUST_LOG=error scripts/timed.sh films xargs -P 4 -I NAME target/debug/mykrut --film app/films/NAME.toml

# the only check needed after a change
[group('fix')]
lint:
    scripts/timed.sh lint cargo clippy --workspace --all-targets -- -D warnings

[group('misc')]
mockr *ARGS:
    RUST_LOG="${RUST_LOG:-info,mykrut_app=debug,mykrut_core=debug}" cargo run --release --bin mykrut -- --mock {{ARGS}}

[group('run')]
run-trace *ARGS:
    RUST_LOG="trace,wgpu_core=info,wgpu_hal=info,naga=info,winit=info" cargo run --bin mykrut -- {{ARGS}}

[group('misc')]
build:
    cargo build

[group('misc')]
buildr:
    cargo build --release

[group('fix')]
check:
    cargo check --workspace --all-targets

[group('test')]
test:
    scripts/timed.sh test cargo test --workspace -- --nocapture

# opens the application (mock mode) in real windows under mutter, weston and Xvfb and checks where its bars are; pictures in tmp/screens/real_window
[group('test')]
real-window:
    cargo build --bin mykrut
    scripts/timed.sh real-window python3 scripts/real_window.py

# long explorer run over seeds FROM..TO in the background; log in tmp/logs/explore.txt, pid in tmp/explore.pid
[group('test')]
explore-bg from='126' to='170':
    mkdir -p tmp/logs
    EXPLORE_FROM={{from}} EXPLORE_TO={{to}} setsid nohup scripts/timed.sh explore cargo test --release -p mykrut explorer_many_seeds -- --ignored > tmp/logs/explore.txt 2>&1 & echo $! > tmp/explore.pid

# without --all, which would also rewrite the path dependencies ../zelazo and ../imagia
[group('fix')]
fmt:
    cargo fmt

[group('fix')]
fmt-check:
    cargo fmt -- --check

[group('fix')]
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

[group('misc')]
ci: fmt-check clippy test

[group('misc')]
clean:
    cargo clean

[group('misc')]
tree:
    @cargo tree -e normal | grep -oE '[a-z0-9_-]+-sys v[0-9.]+' | sort -u > /tmp/mykrut-sys-list.txt; \
    ALLOWED='libc renderdoc-sys libdbus-sys inotify-sys dirs-sys wayland-sys yeslogic-fontconfig-sys linux-raw-sys errno-sys mio-sys'; \
    UNEXPECTED=$(grep -vE "^($(echo $ALLOWED | tr ' ' '|'))" /tmp/mykrut-sys-list.txt | grep -v '^libc') ; \
    if [ -z "$UNEXPECTED" ]; then echo "OK: only kernel/GUI-stack *-sys present"; cat /tmp/mykrut-sys-list.txt; \
    else echo "UNEXPECTED *-sys (review!):"; echo "$UNEXPECTED"; exit 1; fi

[group('setup')]
deps:
    cargo tree --workspace

[group('profiling')]
bloat:
    cargo bloat --release --crates -n 30

[group('run')]
watch:
    cargo watch -x 'check --workspace' -x 'test --workspace'

## release binaries

# Linux portable binary (old glibc compat via zigbuild).
# Requires: cargo install cargo-zigbuild && rustup target add x86_64-unknown-linux-gnu
[group('release')]
binaries:
    rm -rf binaries || true
    mkdir binaries
    scripts/timed.sh binaries cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.28
    cp target/x86_64-unknown-linux-gnu/release/mykrut binaries/linux_mykrut

# Desktop entry and icon for the current user (the binary itself comes from `cargo install --path app`).
[group('release')]
install-desktop:
    install -Dm644 data/mykrut.desktop ~/.local/share/applications/mykrut.desktop
    install -Dm644 app/assets/icons/color/mykrut.svg ~/.local/share/icons/hicolor/scalable/apps/mykrut.svg

# Makes mykrut the one the session bus starts for "Show in folder" of other programs, for the current user, before the file manager of the desktop.
# Undo: rm ~/.local/share/dbus-1/services/org.freedesktop.FileManager1.service
[group('release')]
install-show-in-folder:
    mkdir -p ~/.local/share/dbus-1/services
    sed "s|@BIN@|$(command -v mykrut)|" data/org.freedesktop.FileManager1.service > ~/.local/share/dbus-1/services/org.freedesktop.FileManager1.service

## dependencies / install

[group('setup')]
upgrade:
    cargo upgrade --compatible ignore --incompatible allow
    cargo update

[group('install')]
install *ARGS:
    cargo install --path app {{ARGS}}

## setup
# init = one-time bootstrap of a fresh checkout; sync = re-sync after pulling.

[group('setup')]
init:
    # Rust toolchain is pinned via rust-toolchain.toml (rustup auto-installs it).
    cargo fetch

[group('setup')]
sync:
    cargo fetch

[group('setup')]
setup_sanitizer:
    rustup install nightly
    rustup component add rust-src --toolchain nightly-x86_64-unknown-linux-gnu
    rustup component add llvm-tools-preview --toolchain nightly-x86_64-unknown-linux-gnu

## debugging / sanitizers
# Valgrind (requires valgrind installed)
[group('run')]
runv *ARGS:
    cargo build --bin mykrut --profile rdebug
    valgrind --leak-check=full --show-leak-kinds=definite --track-origins=yes target/rdebug/mykrut {{ARGS}}

# AddressSanitizer (requires nightly + rust-src + llvm-tools-preview; see setup_sanitizer)
[group('run')]
runs *ARGS:
    ASAN_OPTIONS="symbolize=1:detect_leaks=0" RUST_BACKTRACE=1 ASAN_SYMBOLIZER_PATH=$(which llvm-symbolizer) RUSTFLAGS="-Zsanitizer=address" cargo +nightly run --target x86_64-unknown-linux-gnu --bin mykrut {{ARGS}}

## profiling
# perf permissions (one-time):
#   echo '-1' | sudo tee /proc/sys/kernel/perf_event_paranoid

# just samply
[group('profiling')]
samply *ARGS:
    cargo build --bin mykrut --profile rdebug
    samply record target/rdebug/mykrut {{ARGS}}

# just heaptrack; heaptrack_gui "$(ls -t heaptrack.* 2>/dev/null | head -n1)"
[group('profiling')]
heaptrack *ARGS:
    cargo build --bin mykrut --profile rdebug
    heaptrack target/rdebug/mykrut {{ARGS}}

# just hotspot; hotspot perf.data
[group('profiling')]
hotspot *ARGS:
    cargo build --bin mykrut --profile rdebug
    perf record -o perf.data --call-graph dwarf,8192 --aio -z --sample-cpu target/rdebug/mykrut {{ARGS}}
    hotspot


# clippy autofix without formatting, for the edit loop
[group('fix')]
fix-noformat:
    scripts/timed.sh fix-noformat cargo clippy --fix --allow-dirty --allow-staged --all-features --all-targets

# read-only health check
[group('setup')]
doctor:
    #!/usr/bin/env bash
    set +e
    fail=0
    # Pokazuje wersje (pierwsza linia stdout+stderr polecenia), nie tylko OK/BRAK - inaczej
    # "jest" potrafi znaczyc zbyt stara, zeby cokolwiek z tego dzialalo.
    check() {
        local name="$1"; shift
        local out
        if out="$("$@" 2>&1)"; then
            printf "  [OK]   %-32s %s\n" "$name" "$(head -n1 <<<"$out")"
        else
            printf "  [BRAK] %s\n" "$name"
            fail=$((fail + 1))
        fi
    }
    info() {
        local name="$1"; shift
        local out
        if out="$("$@" 2>&1)"; then
            printf "  [OK]   %-32s %s\n" "$name" "$(head -n1 <<<"$out")"
        else
            printf "  [-]    %s (opcjonalne)\n" "$name"
        fi
    }

    echo "Toolchain Rust:"
    check "rustc"              rustc --version
    check "cargo"              cargo --version
    check "toolchain nightly"  rustup run nightly rustc --version
    check "rustfmt (nightly)"  rustup run nightly cargo fmt --version
    check "clippy"             cargo clippy --version
    check "cargo-edit (cargo upgrade)" cargo upgrade --version

    echo ""
    echo "Narzędzia opcjonalne (potrzebne tylko do konkretnych recipe):"
    info "samply"                          samply --version
    info "heaptrack"                       heaptrack --version
    info "perf"                            perf --version
    info "llvm-symbolizer (do 'just runs')" bash -c "command -v llvm-symbolizer"
    info "nightly: rust-src (do 'just runs')" bash -c "rustup component list --toolchain nightly --installed | grep -q rust-src"
    info "nightly: llvm-tools-preview (do 'just runs')" bash -c "rustup component list --toolchain nightly --installed | grep -q llvm-tools"

    echo ""
    echo "Cross-kompilacja (do 'just binaries'):"
    info "cargo-zigbuild"                       cargo-zigbuild --version
    info "zig"                                  zig version
    info "target x86_64-unknown-linux-gnu"      bash -c "rustup target list --installed | grep -q x86_64-unknown-linux-gnu"
    info "target x86_64-pc-windows-gnu"         bash -c "rustup target list --installed | grep -q x86_64-pc-windows-gnu"
    info "mingw-w64 (x86_64-w64-mingw32-gcc)"   bash -c "command -v x86_64-w64-mingw32-gcc"

    echo ""
    if [ "$fail" -eq 0 ]; then
        echo "Wszystko OK."
    else
        echo "$fail wymaganych narzędzi brakuje - uruchom 'just setup', żeby je zainstalować."
        exit 1
    fi

# installs whatever `doctor` flagged as missing
[group('setup')]
setup:
    #!/usr/bin/env bash
    set -e
    # Installs nightly only when missing - updating it is `rustup update`'s job, not setup's.
    rustup toolchain list | grep -q '^nightly' || rustup toolchain install nightly --profile minimal
    rustup component add rustfmt rust-src llvm-tools-preview --toolchain nightly
    rustup component add clippy
    command -v cargo-upgrade >/dev/null 2>&1 || cargo install cargo-edit --locked

    rustup target add x86_64-unknown-linux-gnu
    rustup target add x86_64-pc-windows-gnu
    command -v cargo-zigbuild >/dev/null 2>&1 || cargo install cargo-zigbuild --locked

    # No sudo needed: unpacks straight into ~/.cargo, which is already on PATH. Pinned to
    # x86_64-linux - bump the version or adjust the tarball name for other platforms.
    if ! command -v zig >/dev/null 2>&1; then
        zig_version="0.16.0"
        zig_home="$HOME/.cargo/zig-x86_64-linux-${zig_version}"
        mkdir -p "$HOME/.cargo/bin"
        if [ ! -x "$zig_home/zig" ]; then
            curl -fsSL "https://ziglang.org/download/${zig_version}/zig-x86_64-linux-${zig_version}.tar.xz" \
                | tar -C "$HOME/.cargo" -xJf -
        fi
        ln -sf "$zig_home/zig" "$HOME/.cargo/bin/zig"
    fi

    if ! command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
        echo "mingw-w64 nie znaleziony - zainstaluj: sudo apt install gcc-mingw-w64-x86-64"
    fi

    echo "Gotowe - uruchom 'just doctor', żeby zweryfikować."

# mock mode with a folder of COUNT (default 30000) valid images in Pictures/huge_images, made once in tmp/mock/huge-images
run-mock-huge COUNT="30000" *ARGS:
    MYKRUT_MOCK_IMAGES={{COUNT}} RUST_LOG="${RUST_LOG:-info,mykrut_app=debug,mykrut_core=debug}" cargo run --release --bin mykrut -- --mock {{ARGS}}

# walks through the whole application in release mode, every step timed: tmp/perf/last/summary.txt; just perf --baseline tmp/perf/OTHER compares with an earlier run
[group('profiling')]
perf *ARGS:
    scripts/timed.sh perf scripts/perf.sh {{ARGS}}
