FROM rust:1.79-bookworm AS builder
WORKDIR /app
COPY Cargo.toml rust-toolchain.toml ./
COPY crates ./crates
COPY programs ./programs
RUN cargo build --release -p market-api

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/market-api /usr/local/bin/market-api
ENV API_BIND=0.0.0.0:8080
EXPOSE 8080
USER nobody
CMD ["market-api"]
