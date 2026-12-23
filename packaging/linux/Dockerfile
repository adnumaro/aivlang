# Build from the repository root. See docs/research/linux.md.
FROM rust:1.100.1-slim-trixie@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 AS rust

FROM rust AS workspace
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY tools/cli/ tools/cli/
COPY compiler/ compiler/
COPY backends/beam/ backends/beam/
# Cargo resolves both optional manifests even when the backends are disabled.
COPY backends/javascript/Cargo.toml backends/javascript/
COPY backends/native/Cargo.toml backends/native/
COPY packages/ packages/
COPY runtime/beam/ runtime/beam/
COPY examples/ examples/
ENV CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0

# These are independent builds. A console export needs neither aivc nor the
# PostgreSQL clients. Share only the registry cache between invocations.
# A reused target directory can hide source changes with older timestamps.
FROM workspace AS kit-compiler
RUN --mount=type=cache,id=aiv-linux-crates,target=/usr/local/cargo/registry,sharing=locked \
    cargo build --release --locked -p aivlang --bin aivk --no-default-features && \
    test ! -e target/release/aivc && \
    install -D -t /out target/release/aivk && rm -rf target

FROM workspace AS server-compiler
RUN --mount=type=cache,id=aiv-linux-crates,target=/usr/local/cargo/registry,sharing=locked \
    cargo build --release --locked -p aivlang --bin aivk && \
    install -D -t /out target/release/aivk && rm -rf target

FROM workspace AS transition-compiler
RUN --mount=type=cache,id=aiv-linux-crates,target=/usr/local/cargo/registry,sharing=locked \
    cargo build --release --locked -p aiv-transition --bin aivc && \
    install -D -t /out target/release/aivc && rm -rf target

# All runtime images share OTP and upstream notices.
FROM erlang:29-slim@sha256:bef861ec135904f9e0e3db5544764ae70e2b537c0ca2eb6cab24f19365497288 AS otp
COPY --from=rust /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
ENV LANG=C.UTF-8 HOME=/home/aiv
RUN useradd --uid 10001 --user-group --create-home aiv && \
    install -d -o aiv -g aiv /work
COPY compiler/LICENCE compiler/README.md /opt/aiv/notices/core/
COPY compiler/licences/ /opt/aiv/notices/core/licences/

FROM otp AS kit
COPY --from=kit-compiler /out/aivk /usr/local/bin/
USER 10001:10001
WORKDIR /work
RUN --network=none aivk new hello && aivk prepare hello --plan >plan.json && \
    grep -F '"kit":"console"' plan.json && grep -F '"required":[]' plan.json && \
    aivk prepare hello && test "$(aivk run hello)" = 'Hello, Aiv!' && \
    aivk new workshop --web && aivk prepare workshop --plan >plan.json && \
    grep -F '"kit":"server"' plan.json && grep -F '"required":[]' plan.json && \
    ! aivk prepare workshop >plan.json 2>diagnosis && \
    test ! -s plan.json && grep -F '"code":"X107"' diagnosis && \
    rm -rf hello workshop plan.json diagnosis && \
    test ! -e /usr/local/bin/aiv-beam && test ! -e /usr/local/bin/aiv-libs && \
    test ! -e /usr/local/bin/aivc
ENTRYPOINT ["aivk"]
CMD ["--help"]

# Export a checked Kit for a compatible host that already provides OTP.
FROM scratch AS kit-files
COPY --from=kit /usr/local/bin/aivk /bin/
COPY --from=kit /opt/aiv/notices/ /notices/

# The separate transition compiler invokes clang++ at run time.
FROM otp AS toolchain
RUN rm /etc/apt/sources.list.d/debian.sources && \
    snapshot='https://snapshot.debian.org/archive' && \
    opts='[check-valid-until=no signed-by=/usr/share/keyrings/debian-archive-keyring.pgp]' && \
    echo "deb $opts $snapshot/debian/20261218T000000Z/ trixie main" > /etc/apt/sources.list && \
    echo "deb $opts $snapshot/debian-security/20261218T000000Z/ trixie-security main" >> /etc/apt/sources.list && \
    echo 'Acquire::https::CaInfo "/etc/ssl/certs/ca-certificates.crt";' > /etc/apt/apt.conf.d/99ca && \
    apt-get -o Acquire::Retries=3 update --error-on=any && \
    apt-get -o Acquire::Retries=3 install -y --no-install-recommends clang curl ca-certificates && \
    rm -rf /var/lib/apt/lists/* /etc/apt/sources.list /etc/apt/apt.conf.d/99ca

FROM otp AS server
COPY --from=server-compiler /out/aivk /usr/local/bin/
USER 10001:10001
WORKDIR /work
RUN --network=none set -eu; \
    test ! -e /usr/local/bin/aiv-libs; test ! -e /usr/local/bin/aiv-beam; test ! -e /usr/local/bin/aivc; \
    for profile in web records ui; do \
        aivk new workshop "--$profile"; \
        aivk prepare workshop >report.json; \
        grep -F '"required":[]' report.json; grep -F '"installed":[]' report.json; \
        AIV_PRIVATE_TERMS=none aivk bundle workshop --out service; \
        test "$(escript service/app.escript --check)" = OK; \
        rm -rf workshop service report.json; \
    done
ENTRYPOINT ["aivk"]
CMD ["--help"]

# Only the full image builds optional console adapters. Decimal needs elixirc.
FROM elixir:1.20.5-otp-29-slim@sha256:26c1b699eeb46518c8782681d42d60464002f4f8edc103ae01c5321c1cf28831 AS decimal-compiler

# The final image receives only the adapter modules and their notices.
FROM toolchain AS adapters
COPY --from=decimal-compiler /usr/local/lib/elixir/ /usr/local/lib/elixir/
ENV PATH="/usr/local/lib/elixir/bin:${PATH}" LANG=C.UTF-8
ARG TARGETARCH
WORKDIR /adapters
RUN case "$TARGETARCH" in \
        arm64) cpu=aarch64; sha=d1d1a9d53f6b317c0563a4806873c8ccace54291ead023373728af379402d4f1 ;; \
        amd64) cpu=x86_64; sha=2ba2afb66ca9f6dcc01a4a6e9169b6942963bad6483bec9571ddc078cfe6f41f ;; \
        *) exit 1 ;; \
    esac && \
    curl -q --proto '=https' --proto-redir '=https' -fsSL --max-time 120 \
        "https://github.com/gleam-lang/gleam/releases/download/v1.19.2/gleam-v1.19.2-$cpu-unknown-linux-musl.tar.gz" \
        -o gleam.tar.gz && \
    echo "$sha  gleam.tar.gz" | sha256sum -c - && \
    tar -xzf gleam.tar.gz -C /usr/local/bin gleam
COPY packages/adapters/install.sh ./
RUN sh install.sh

FROM toolchain AS aiv
COPY --from=adapters /adapters/bin/aiv-beam/ /usr/local/bin/aiv-beam/
COPY examples/equations/ /opt/aiv/examples/equations/
COPY examples/external/ /opt/aiv/examples/external/
COPY examples/tasks/ /opt/aiv/examples/tasks/
COPY examples/records/ /opt/aiv/examples/records/
COPY examples/transfer/ /opt/aiv/examples/transfer/
# A local checkout may create source files with mode 0600.
RUN --network=none chmod -R a+rX /opt/aiv/examples
COPY --from=server-compiler /out/aivk /usr/local/bin/
COPY --from=transition-compiler /out/aivc /usr/local/bin/
USER 10001:10001
WORKDIR /work
RUN --network=none aivk --version && aivc --version && test ! -e /usr/local/bin/aiv-libs
# Only this disposable smoke project skips live advisory queries.
RUN --network=none cp -R /opt/aiv/examples/external ./external && \
    sed -i 's/^policy = "strict"$/policy = "skip"/' external/aiv.toml && \
    output=$(aivk run external) && test "$output" = 'STRASSE 0.3 cba' && \
    rm -rf external
ENTRYPOINT ["aivk"]
CMD ["--help"]
