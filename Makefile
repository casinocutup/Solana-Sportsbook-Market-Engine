.PHONY: fmt clippy test api cli build-program

fmt:
	cargo fmt --all

clippy:
	cargo clippy --workspace --all-targets --exclude sportsbook_market_engine -- -D warnings

test:
	cargo test --workspace --exclude sportsbook_market_engine

api:
	cargo run -p market-api

cli:
	cargo run -p market-cli -- --help

build-program:
	anchor build
