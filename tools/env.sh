# Loads the Rust toolchain kept in this folder: `. tools/env.sh` from Git Bash.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export RUSTUP_HOME="$(cygpath -w "$ROOT/toolchain/rustup")" CARGO_HOME="$(cygpath -w "$ROOT/toolchain/cargo")" PATH="$ROOT/toolchain/cargo/bin:$PATH"
