# Compatibility test for the Ubuntu 22.04-built Debian package, using WebKitGTK
# from Ubuntu 24.04. No package installation or configuration on the host.
FROM qboot-m11-ubuntu22-final:local AS release
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
COPY --from=release /output/*.deb /tmp/qboot.deb
RUN apt-get update && apt-get install -y --no-install-recommends /tmp/qboot.deb xvfb xauth dbus-x11 \
    && rm -rf /var/lib/apt/lists/* && useradd --create-home --shell /bin/bash qboot-smoke
RUN set +e; runuser -l qboot-smoke -c 'dbus-run-session -- xvfb-run -a timeout 12s /usr/bin/qboot-app' > /tmp/native-smoke.log 2>&1; \
    status=$?; cat /home/qboot-smoke/.config/qboot/log/*.log >> /tmp/native-smoke.log; \
    cat /tmp/native-smoke.log; test "$status" -eq 124 && grep -q 'first frame' /tmp/native-smoke.log && ! grep -q 'panicked' /tmp/native-smoke.log
