set -e
must_fail() { if "$@" > /tmp/r 2>&1; then tail -5 /tmp/r; echo "REVERT-DID-NOT-FAIL $*"; exit 9; fi; grep -E "test result|panicked|FAILED" /tmp/r | head -4; echo "REVERT-FAILS $*"; }
scripts/gpui-checks.sh --crates ardia-app clippy
cargo test -p ardia-ui --lib native_retire 2>&1 | grep -E "test result|FAILED|panicked"
cargo test -p ardia-app --lib page_view 2>&1 | grep -E "test result|FAILED|panicked"
python3 scripts/io-revert.py crates/ardia-ui/src/window/native_views.rs $'        let_go_of_a_reused_address(pointer, cx);\n' ''
RUSTFLAGS="$RUSTFLAGS -A dead_code" must_fail cargo test -p ardia-ui --lib native_retire
python3 scripts/io-revert.py crates/ardia-app/src/coordinator/window_host.rs 'views.extract_if(|_, view| view.handle() == gone)' 'views.extract_if(|_, _| false)'
must_fail cargo test -p ardia-app --lib a_page_view_chromium
