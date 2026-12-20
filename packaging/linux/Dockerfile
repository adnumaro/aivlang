# Build from the repository root. See docs/research/linux.md.
FROM rust:1.100.1-slim-trixie@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 AS rust

FROM rust AS compiler
WORKDIR /src
COPY Cargo.toml Cargo.lock build.rs ./
COPY src/ src/
COPY core/ core/
COPY runtime/ runtime/
COPY examples/ examples/
ENV CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0
# A reused target directory can hide source changes with older timestamps.
RUN --mount=type=cache,id=aiv-linux-crates,target=/usr/local/cargo/registry,sharing=locked \
    cargo build --locked --release -p aivlang -p aiv-transition && \
    install -D -t /out target/release/aivk target/release/aivc && rm -rf target

# Match the OTP release in the Elixir build stage. The native transition
# compiler invokes clang++ at run time, including on an offline machine.
FROM erlang:29-slim@sha256:bef861ec135904f9e0e3db5544764ae70e2b537c0ca2eb6cab24f19365497288 AS toolchain
COPY --from=rust /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
RUN rm /etc/apt/sources.list.d/debian.sources && \
    snapshot='https://snapshot.debian.org/archive' && \
    opts='[check-valid-until=no signed-by=/usr/share/keyrings/debian-archive-keyring.pgp]' && \
    echo "deb $opts $snapshot/debian/20261218T000000Z/ trixie main" > /etc/apt/sources.list && \
    echo "deb $opts $snapshot/debian-security/20261218T000000Z/ trixie-security main" >> /etc/apt/sources.list && \
    echo 'Acquire::https::CaInfo "/etc/ssl/certs/ca-certificates.crt";' > /etc/apt/apt.conf.d/99ca && \
    apt-get -o Acquire::Retries=3 update --error-on=any && \
    apt-get -o Acquire::Retries=3 install -y --no-install-recommends clang curl ca-certificates && \
    rm -rf /var/lib/apt/lists/* /etc/apt/sources.list /etc/apt/apt.conf.d/99ca

# Mix is only used to assemble the locked BEAM applications.
FROM elixir:1.20.5-otp-29-slim@sha256:26c1b699eeb46518c8782681d42d60464002f4f8edc103ae01c5321c1cf28831 AS driver
COPY --from=rust /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
ENV MIX_ENV=prod MIX_REBAR3=/usr/local/bin/rebar3 ERL_FLAGS="+S 2:2" \
    HEX_CACERTS_PATH=/etc/ssl/certs/ca-certificates.crt
WORKDIR /driver
# The published Hex 2.8.0 archive for Elixir 1.16 fails to load on OTP 29.
ADD --checksum=sha256:9eec4db0594ceb1b05d100d253e67191388028203a3f466ed6118fa0db8f885f \
    https://codeload.github.com/hexpm/hex/tar.gz/refs/tags/v2.8.0 /tmp/hex.tar.gz
RUN --network=none tar -xzf /tmp/hex.tar.gz -C /tmp && cd /tmp/hex-2.8.0 && mix install
COPY runtime/postgres/mix.exs runtime/postgres/mix.lock ./
RUN mix deps.get --only prod --check-locked
RUN --network=none mix deps.compile && \
    mkdir -p /opt/aiv/lib /opt/aiv/notices && \
    cp --parents deps/*/LIC* deps/*/README.md /opt/aiv/notices/ && \
    cd /driver/_build/prod/lib && cp -R --parents */ebin /opt/aiv/lib/ && \
    cd /usr/local/lib/elixir/lib && cp -R --parents elixir/ebin logger/ebin /opt/aiv/lib/

# Reuse the driver's Elixir distribution and the runtime's HTTPS client.
# The final image receives only the adapter modules and their notices.
FROM toolchain AS adapters
COPY --from=driver /usr/local/lib/elixir/ /usr/local/lib/elixir/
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
COPY runtime/beam/install.sh ./
RUN sh install.sh

FROM toolchain AS aiv
ENV LANG=C.UTF-8 ERL_LIBS=/opt/aiv/lib HOME=/home/aiv
RUN useradd --uid 10001 --user-group --create-home aiv && \
    install -d -o aiv -g aiv /work
COPY --from=driver /opt/aiv/ /opt/aiv/
COPY --from=adapters /adapters/bin/aiv-beam/ /usr/local/bin/aiv-beam/
COPY core/LICENCE core/README.md /opt/aiv/notices/core/
COPY core/licences/ /opt/aiv/notices/core/licences/
COPY runtime/arm64/UNICODE-LICENSE.txt /opt/aiv/notices/arm64/
COPY examples/equations/ /opt/aiv/examples/equations/
COPY examples/external/ /opt/aiv/examples/external/
COPY examples/tasks/ /opt/aiv/examples/tasks/
COPY examples/records/ /opt/aiv/examples/records/
COPY examples/transfer/ /opt/aiv/examples/transfer/
# A local checkout may create source files with mode 0600.
RUN --network=none chmod -R a+rX /opt/aiv/examples
COPY --from=compiler /out/ /usr/local/bin/
USER 10001:10001
WORKDIR /work
RUN --network=none aivk --version && aivc --version && \
    erl -noshell -eval '{ok, _} = application:ensure_all_started(postgrex), halt().'
# Only this disposable smoke project skips live advisory queries.
RUN --network=none cp -R /opt/aiv/examples/external ./external && \
    sed -i 's/^policy = "strict"$/policy = "skip"/' external/aiv.toml && \
    output=$(aivk run external) && test "$output" = 'STRASSE 0.3 cba' && \
    rm -rf external
ENTRYPOINT ["aivk"]
CMD ["--help"]
