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

# with Vibe and Claude Code for the second look: docker build --target eye
FROM python:3.13-slim AS claude
ARG TARGETARCH=amd64 CLAUDE=2.1.358
RUN python -c "import io,tarfile,urllib.request as u; a={'amd64':'x64'}.get('$TARGETARCH','$TARGETARCH'); n='claude-code-linux-'+a; \
b=u.urlopen(f'https://registry.npmjs.org/@anthropic-ai/{n}/-/{n}-$CLAUDE.tgz').read(); \
t=tarfile.open(fileobj=io.BytesIO(b)); open('/claude','wb').write(t.extractfile('package/claude').read())" && chmod 755 /claude && /claude --version

FROM python:3.13-slim AS eye
RUN pip install --no-cache-dir --no-compile mistral-vibe==3.1.0
COPY --from=claude /claude /usr/local/bin/claude
COPY --from=build /src/target/release/magpie /magpie
ENV MAGPIE_LISTEN=0.0.0.0:3131 MAGPIE_DATA=/data MAGPIE_VIBE=/usr/local/bin/vibe MAGPIE_CLAUDE=/usr/local/bin/claude \
    MAGPIE_VIBE_KEY_FILE=/data/vibe.key MAGPIE_CLAUDE_KEY_FILE=/data/claude.key
EXPOSE 3131
CMD ["/magpie"]

FROM scratch
COPY --from=build /src/target/release/magpie /magpie
ENV MAGPIE_LISTEN=0.0.0.0:3131 MAGPIE_DATA=/data
EXPOSE 3131
CMD ["/magpie"]
