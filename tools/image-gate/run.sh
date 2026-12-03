#!/bin/sh
# THE IMAGE GATE (RFC 010 Amendment 3, D): the image a release publishes does what a person would do with it, before it is pushed or
# attested. `--version` is not evidence that a thing works: every image up to 0.11.0 answered it and could not run prikk (IS-87).
#
#   tools/image-gate/run.sh IMAGE
#
# It starts the server in IMAGE **with the flags of docs/container.md** (with a sign-in provider named, so that the server also proves the
# sandbox of its `curl`), waits for its listening line, makes an account and a token with the operator commands, creates a repository
# (201) and reads its page and its refs (200). Everything is thrown away. **No secret is printed**: the token stays in a variable and goes
# to curl on its standard input, never onto a command line or into a file.
#
#   CONTAINER_ENGINE  docker (default) or podman
#   GATE_FLAGS        used INSTEAD of the documented flags (to measure which are needed: set it empty to give none)
#   GATE_PORT         the port of 127.0.0.1 to publish on (default 18080)
set -eu

image=${1:?usage: tools/image-gate/run.sh IMAGE}
engine=${CONTAINER_ENGINE:-docker}
port=${GATE_PORT:-18080}
# The flags of docs/container.md, word for word (a test of planeter-pin-check holds the two together).
docker_flags="--security-opt seccomp=unconfined --security-opt apparmor=unconfined --security-opt systempaths=unconfined"
docker_ubuntu_flags="--security-opt seccomp=unconfined --security-opt apparmor=planeter-container --security-opt systempaths=unconfined"
podman_flags="--security-opt unmask=/proc/*"
case "$engine" in
  docker)
    documented=$docker_flags
    # A host that withholds user namespaces from programs without a profile (Ubuntu 23.10 and later) needs the profile of
    # docs/container.md loaded, and named instead of `unconfined`.
    if [ "$(cat /proc/sys/kernel/apparmor_restrict_unprivileged_userns 2> /dev/null || true)" = 1 ]; then
      documented=$docker_ubuntu_flags
    fi
    ;;
  podman) documented=$podman_flags ;;
  *) echo "image-gate: CONTAINER_ENGINE must be docker or podman" >&2; exit 2 ;;
esac
flags=${GATE_FLAGS-$documented}
# The flags are words, and `/proc/*` is not a file pattern of this machine.
set -f

name="planeter-gate-$$"
volume="planeter-gate-data-$$"
body=$(mktemp "${TMPDIR:-/tmp}/image-gate.XXXXXX")
cleanup() {
  "$engine" rm -f -v "$name" > /dev/null 2>&1 || true
  "$engine" volume rm "$volume" > /dev/null 2>&1 || true
  rm -f "$body"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

fail() {
  echo "image-gate: FAILED: $1" >&2
  echo "--- the server's log ---" >&2
  "$engine" logs "$name" >&2 2>&1 || true
  exit 1
}

echo "image-gate: $engine, image $image"
echo "image-gate: flags: ${flags:-(none)}"
# shellcheck disable=SC2086  # the flags are words
"$engine" run -d --name "$name" $flags \
  -p "127.0.0.1:$port:8080" \
  -v "$volume:/var/lib/planeter" \
  -e PLANETER_TRUSTED_PROXIES=10.0.0.0/8,172.16.0.0/12,192.168.0.0/16 \
  -e PLANETER_CONTENT_ORIGIN=https://raw.invalid \
  -e PLANETER_ARTIFACT_DIR=/var/lib/planeter/artifacts \
  -e PLANETER_OIDC_ISSUER=https://idp.invalid \
  -e PLANETER_OIDC_CLIENT_ID=image-gate \
  -e PLANETER_OIDC_REDIRECT_URI=https://forge.invalid/login/oidc/callback \
  "$image" > /dev/null || { echo "image-gate: FAILED: the container could not be started" >&2; exit 1; }

n=0
until "$engine" logs "$name" 2>&1 | grep -q '^planeter listening on '; do
  [ "$("$engine" inspect --format '{{.State.Running}}' "$name")" = true ] || fail "the server did not start"
  n=$((n + 1))
  [ "$n" -le 150 ] || fail "no listening line in 30 s"
  sleep 0.2
done
"$engine" logs "$name" 2>&1 | grep '^planeter listening on '

"$engine" exec "$name" planeter operator account create gate --name Gate > /dev/null || fail "the account could not be made"
echo "image-gate: account made"
token=$("$engine" exec "$name" planeter operator token create gate --name image-gate --scope full 2> /dev/null) || fail "the token could not be made"
[ -n "$token" ] || fail "the token command printed nothing"
echo "image-gate: token made (not shown)"

check() { # WANT GOT LABEL
  echo "image-gate: $3 -> $2"
  [ "$2" = "$1" ] || { head -c 600 "$body" >&2; echo >&2; fail "$3 gave $2, not $1"; }
}
base="http://127.0.0.1:$port"
got=$(printf 'header = "Authorization: Bearer %s"\n' "$token" | curl --config - -s -m 60 -o "$body" -w '%{http_code}' \
  -H 'Content-Type: application/json' --data '{"owner":"gate","name":"forge","visibility":"public"}' "$base/api/v1/repos") || got="no answer"
token=""
check 201 "$got" "create a repository (POST /api/v1/repos)"
# A public repository, read as anybody would.
got=$(curl -s -m 60 -o "$body" -w '%{http_code}' "$base/gate/forge") || got="no answer"
check 200 "$got" "read its page (GET /gate/forge)"
got=$(curl -s -m 60 -o "$body" -w '%{http_code}' "$base/api/v1/repos/gate/forge/refs") || got="no answer"
check 200 "$got" "read its refs (GET /api/v1/repos/gate/forge/refs)"
echo "image-gate: PASSED"
