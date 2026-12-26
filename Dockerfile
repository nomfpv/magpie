FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
# the crates first, so a change in src does not build them again
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release --locked
COPY assets assets
COPY web web
COPY src src
RUN touch src/main.rs && cargo build --release --locked

# with Mistral's Vibe for the second look: docker build --target vibe
FROM python:3.13-slim AS vibe
RUN pip install --no-cache-dir --no-compile mistral-vibe==3.1.0
COPY --from=build /src/target/release/magpie /magpie
ENV MAGPIE_LISTEN=0.0.0.0:3131 MAGPIE_DATA=/data MAGPIE_VIBE=/usr/local/bin/vibe
EXPOSE 3131
CMD ["/magpie"]

FROM scratch
COPY --from=build /src/target/release/magpie /magpie
ENV MAGPIE_LISTEN=0.0.0.0:3131 MAGPIE_DATA=/data
EXPOSE 3131
CMD ["/magpie"]
