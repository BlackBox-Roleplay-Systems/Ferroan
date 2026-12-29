# SPDX-License-Identifier: MIT
# Compiler tag is rust-toolchain.toml's channel. The toolchain file is not
# copied: it would download clippy and rustfmt, which this build does not run.
FROM rust:1.100.0-bookworm AS build
# ferroan-scripting's build script compiles the pinned SLua engine with CMake
# (D151); the rust image has the C++ compiler and curl but not CMake or Ninja.
RUN apt-get update \
 && apt-get install --yes --no-install-recommends cmake ninja-build \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY tools ./tools
COPY xtask ./xtask
# The production JPEG terrain save embeds this fixture byte for byte
# (crates/ferroan-scene/src/terrain_image.rs, D263 and TB391), and the map
# tile service serves the recording's water reply bytes from another
# (crates/ferroan-services/src/mapimage/service.rs, D-Q30); .dockerignore
# admits these two through staged exceptions and keeps every other fixture
# out of the context.
COPY fixtures/terrain-image/defaultstripe.png ./fixtures/terrain-image/defaultstripe.png
COPY fixtures/mapimage/water.jpg ./fixtures/mapimage/water.jpg
RUN cargo build --locked --release -p ferroan-region -p ferroan-robust

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 --home-dir /app --shell /usr/sbin/nologin app \
 && mkdir -p /app/config /app/data /app/logdata \
 && chown -R app:app /app
COPY --from=build --chown=app:app /src/target/release/ferroan-robust /app/ferroan-robust
USER app
WORKDIR /app
ENV LOGDIR=/app/logdata
ENTRYPOINT ["/app/ferroan-robust"]
