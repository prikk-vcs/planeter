# planeter server image. Built by .github/workflows/release.yml from the PREBUILT, attested release
# binaries (staged under ctx/<arch>/planeter) — this file never compiles Rust. It bundles the two
# runtime prerequisites a bare binary would otherwise need on the host: a pinned prikk release
# (dependency-ledger PK-26), bubblewrap (the sandbox, RFC 001 T4) and curl (the confined outbound
# HTTPS client behind the egress guard — OIDC discovery/JWKS/token exchange). `prlimit` (the memory
# ceiling, RFC 011 D-2) comes from util-linux, which the base image carries as an Essential package; the
# build checks it below so an image without it cannot be produced.
#
# Running it: planeter's sandbox needs security options a plain `run` does not give. docs/container.md has the command for each runtime,
# what each option loosens and why. The server refuses to start where its sandbox cannot work, and release.yml runs each image with those
# options, makes a repository and reads it, before it publishes it.
# Debian 13 "trixie" (glibc 2.41), the multi-arch index digest of `trixie-20261123-slim` (13.8), read from the registry on 2026-11-24 (D-51; moved from `trixie-20261104-slim` `a72b4433…` for glibc 2.41-12+deb13u5, zlib 1.3.1-1+deb13u1 (CVE-2026-85091) and OpenSSL 3.5.9, and before that from the 2026-10-27 build `f6b08b09…` for apt 3.0.4, DSA-6607-1; was bookworm-slim, glibc 2.36, which the
# release binaries — built on glibc-2.39 runners — cannot start on: GLIBC_2.38 not found). `release.yml` runs the image and checks the glibc before any push.
FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0

ARG TARGETARCH
ARG PRIKK_VERSION=0.63.0

RUN apt-get update \
 && apt-get install -y --no-install-recommends bubblewrap ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && prlimit --version

# prikk: the exact release asset for this architecture, checked against the expected value the tree holds (prikk.sha256, IS-102) before
# extraction. The `.sha256` published beside the asset is not asked: it finds a damaged download, not a replaced one.
COPY prikk.sha256 /tmp/prikk.sha256
RUN set -eu; \
    case "$TARGETARCH" in \
      amd64) T=x86_64-unknown-linux-gnu ;; \
      arm64) T=aarch64-unknown-linux-gnu ;; \
      *) echo "unsupported TARGETARCH: $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    cd /tmp; \
    curl -fsSLO "https://github.com/prikk-vcs/prikk/releases/download/${PRIKK_VERSION}/prikk-${T}.tar.gz"; \
    want="$(grep -F "  prikk-${T}.tar.gz" /tmp/prikk.sha256)"; \
    echo "$want" | sha256sum -c -; \
    tar -xzf "prikk-${T}.tar.gz" -C /usr/local/bin prikk; \
    rm -f "prikk-${T}.tar.gz" prikk.sha256; \
    prikk --version

COPY ctx/${TARGETARCH}/planeter /usr/local/bin/planeter

RUN useradd --system --uid 10001 --home /var/lib/planeter --shell /usr/sbin/nologin planeter \
 && mkdir -p /var/lib/planeter \
 && chown planeter:planeter /var/lib/planeter

USER planeter
WORKDIR /var/lib/planeter
ENV PLANETER_ADDR=0.0.0.0:8080 \
    PLANETER_REPOS_ROOT=/var/lib/planeter/repos \
    PLANETER_DB=/var/lib/planeter/planeter.db
VOLUME ["/var/lib/planeter"]
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/planeter"]
