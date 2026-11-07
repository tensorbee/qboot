set -eu
cd /work
export CARGO_NET_OFFLINE=true
python3 /tmp/decision-packet-verify.py
cargo xtask extractor
cargo test -p qboot-core --lib --test interview --test code_loop --test replanning --test execution --test operator_questions --test context --test catalogue --test decision_packets
cargo test -p qboot-extract-worker --test engine
cargo test -p qboot-model --lib --test client
cargo clippy -p qboot-core -p qboot-model -p qboot-extract-worker --all-targets -- -D warnings
