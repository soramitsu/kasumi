# Official Docker Hub rust:1.97.1-bookworm, resolved 2026-09-08.
ARG RUST_BUILD_IMAGE=rust:1.97.1-bookworm@sha256:0e2bcaef56d041a486784e54104a81aebe0da44bd03019bd70bc0401e42e4a97
# Bookworm's OpenSSL 3.0 lacks X25519MLKEM768. Build the pinned LTS
# libraries on the same libc baseline as the validation interpreter.
FROM ${RUST_BUILD_IMAGE} AS probe-openssl
WORKDIR /build
RUN curl --fail --silent --show-error --location --retry 3 \
      https://github.com/openssl/openssl/releases/download/openssl-3.5.10/openssl-3.5.10.tar.gz -o openssl.tar.gz \
    && echo '809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03  openssl.tar.gz' | sha256sum -c - \
    && tar -xzf openssl.tar.gz --strip-components=1 \
    && ./Configure shared no-tests --prefix=/opt/kasumi-probe-openssl --openssldir=/etc/ssl --libdir=lib \
    && SOURCE_DATE_EPOCH="$(stat -c %Y VERSION.dat)" make -j2 build_libs apps/openssl

FROM ${RUST_BUILD_IMAGE}
RUN rm -f /etc/apt/sources.list /etc/apt/sources.list.d/* \
    && printf '%s\n' \
      'deb [check-valid-until=no] https://snapshot.debian.org/archive/debian/20260908T000000Z bookworm main' \
      'deb [check-valid-until=no] https://snapshot.debian.org/archive/debian/20260908T000000Z bookworm-updates main' \
      'deb [check-valid-until=no] https://snapshot.debian.org/archive/debian-security/20260908T000000Z bookworm-security main' \
      > /etc/apt/sources.list \
    && apt-get update \
    && apt-get install -y --no-install-recommends clang cmake patchelf python3 ripgrep \
    && rm -rf /var/lib/apt/lists/*
# The probes and the test certificate generator use private libraries. This also
# works for isolated children whose environment is rebuilt by the gate.
COPY --from=probe-openssl /build/libssl.so.3 /build/libcrypto.so.3 /opt/kasumi-probe-openssl/lib/
COPY --from=probe-openssl /build/apps/openssl /opt/kasumi-probe-openssl/bin/openssl
ENV PATH=/opt/kasumi-probe-openssl/bin:$PATH
RUN for module in /opt/kasumi-probe-openssl/bin/openssl /usr/lib/python3.11/lib-dynload/_ssl.*.so /usr/lib/python3.11/lib-dynload/_hashlib.*.so; do \
      patchelf --force-rpath --set-rpath /opt/kasumi-probe-openssl/lib "$module" || exit 1; \
    done \
    && openssl list -tls-signature-algorithms | grep -qw mldsa65 \
    && python3 -I -B -S -c 'import hashlib, ssl; assert ssl.OPENSSL_VERSION.startswith("OpenSSL 3.5.10 ")'
WORKDIR /workspace
# Compile the locked AWS-LC source even if the host image gains a system copy.
ENV CARGO_TARGET_DIR=/workspace/target/linux-validation AWS_LC_SYS_USE_SYSTEM=0
RUN rustup component add clippy rustfmt
