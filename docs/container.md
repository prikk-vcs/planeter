# Running the container image

The image `ghcr.io/prikk-vcs/planeter:<version>` carries `planeter`, `prikk`, `bwrap`, `prlimit` and `curl`. **It needs security options
that a plain `run` does not give.** planeter runs `prikk` (and `curl`, for a sign-in provider) inside its own sandbox, made with
`bwrap`, and a container runtime's defaults forbid a program to make one.

**The server checks this before it listens.** If the sandbox cannot run its program, it does not start, and says why in one line:

```text
planeter: refusing to start: the sandbox cannot run `prikk` (bwrap: …); what it needs is described in …/docs/container.md
```

Replace `<version>`, the two example host names and the proxy ranges (see *Settings*) in the commands below.

## Docker

```sh
docker run -d --name planeter \
  --security-opt seccomp=unconfined \
  --security-opt apparmor=unconfined \
  --security-opt systempaths=unconfined \
  -p 127.0.0.1:8080:8080 \
  -v planeter-data:/var/lib/planeter \
  -e PLANETER_TRUSTED_PROXIES=10.0.0.0/8,172.16.0.0/12,192.168.0.0/16 \
  -e PLANETER_CONTENT_ORIGIN=https://raw.example.org \
  -e PLANETER_ARTIFACT_DIR=/var/lib/planeter/artifacts \
  ghcr.io/prikk-vcs/planeter:<version>
```

**If the host is Ubuntu 23.10 or later**, or any host where `cat /proc/sys/kernel/apparmor_restrict_unprivileged_userns` prints `1`, the
command above does not work: use the one under *Docker on an Ubuntu host*.

## Docker on an Ubuntu host

Such a host lets a program make a user namespace only if an AppArmor profile says it may. Once, as root on the host, load a profile for
the container:

```sh
sudo tee /etc/apparmor.d/planeter-container > /dev/null <<'EOF'
abi <abi/4.0>,
include <tunables/global>
profile planeter-container flags=(unconfined) {
  userns,
}
EOF
sudo apparmor_parser -r /etc/apparmor.d/planeter-container
```

Then name it:

```sh
docker run -d --name planeter \
  --security-opt seccomp=unconfined \
  --security-opt apparmor=planeter-container \
  --security-opt systempaths=unconfined \
  -p 127.0.0.1:8080:8080 \
  -v planeter-data:/var/lib/planeter \
  -e PLANETER_TRUSTED_PROXIES=10.0.0.0/8,172.16.0.0/12,192.168.0.0/16 \
  -e PLANETER_CONTENT_ORIGIN=https://raw.example.org \
  -e PLANETER_ARTIFACT_DIR=/var/lib/planeter/artifacts \
  ghcr.io/prikk-vcs/planeter:<version>
```

## Rootless Podman

```sh
podman run -d --name planeter \
  --security-opt 'unmask=/proc/*' \
  -p 127.0.0.1:8080:8080 \
  -v planeter-data:/var/lib/planeter \
  -e PLANETER_TRUSTED_PROXIES=10.0.0.0/8,172.16.0.0/12,192.168.0.0/16 \
  -e PLANETER_CONTENT_ORIGIN=https://raw.example.org \
  -e PLANETER_ARTIFACT_DIR=/var/lib/planeter/artifacts \
  ghcr.io/prikk-vcs/planeter:<version>
```

## Upgrading the database

A release can carry **a database upgrade that an older planeter cannot undo** (0.17.0, schema version 2, is the first). The server does not run it at its start: **it refuses the file and says what to do**, and changes nothing. The command is `planeter operator database upgrade`, and **the image's entry point is `planeter`**, so the command is what follows the image's name. Run it with the server's container **stopped**, against the volume, **after a copy**: the program makes none, and the copy is the only way back.

```sh
# 1. stop the server (the container keeps its name and its volume)
docker stop planeter

# 2. the copy: the whole volume, into a volume of its own
docker container run --rm --user root --entrypoint cp \
  -v planeter-data:/from:ro -v planeter-data-copy:/to \
  ghcr.io/prikk-vcs/planeter:<version> -a /from/. /to/

# 3. look first (it writes nothing): the upgrades waiting, the room it needs and what is free
docker container run --rm -v planeter-data:/var/lib/planeter \
  ghcr.io/prikk-vcs/planeter:<version> operator database upgrade

# 4. then do it
docker container run --rm -v planeter-data:/var/lib/planeter \
  ghcr.io/prikk-vcs/planeter:<version> operator database upgrade --yes

# 5. start the new version on the same volume: replace the container (`docker rm planeter`), then the `docker run -d --name planeter …` of
#    the section above, with the new <version>
```

With Podman, the same commands (`podman` for `docker`). **The command opens the database only: it needs none of the security options of the server** (it starts no `prikk` and no sandbox), and **it takes the same lock the server does**, so while the older server still runs on the volume it refuses (*The server is running. Stop it, run this command again, then start it.*, exit 3) and changes nothing; on a volume that is already up to date it only says there is nothing to do. Replace `planeter-data` with the name of your volume; if you set `PLANETER_DB` in the server's container, give the same `-e PLANETER_DB=…` to these commands. **The way back is the volume `planeter-data-copy`**: stop the new container and run the old image on a volume made from it; do not run 0.14.0, 0.15.0 or 0.16.0 on the upgraded volume (0.15.0 and 0.16.0 refuse it, 0.14.0 fails at the first write to a repository). If the volume is short of room, the command says how much it needs and how much is free (*Bringing the database up to date needs … of free room in …*) and changes nothing.

## What each option loosens, and why it is needed

These options loosen **the container's own confinement around planeter**. planeter's sandbox around each `prikk` and `curl` call is the same
as outside a container. No option adds a capability, and `--privileged` is not needed.

| Option | What it loosens | Without it, the sandbox says |
|---|---|---|
| `seccomp=unconfined` (Docker) | Docker's system-call filter is removed **altogether** for this container, not only for the calls `bwrap` makes (making namespaces, mounting). | `No permissions to create a new namespace` |
| `apparmor=unconfined` (Docker) | The `docker-default` AppArmor profile, which forbids mounting, is not applied. | `Failed to make / slave: Permission denied` |
| `apparmor=planeter-container` (Docker, Ubuntu host) | The same, and the processes of this container may make user namespaces on a host that otherwise withholds them. Nothing else on the host changes. | with `unconfined` instead: `loopback: Failed RTM_NEWADDR: Operation not permitted` |
| `systempaths=unconfined` (Docker) | The parts of `/proc` and `/sys` Docker hides or makes read-only are visible as the kernel presents them. The kernel mounts a fresh `/proc` for the sandbox only if the container's own is not partly covered. The server still runs as an unprivileged user (uid 10001). | `Can't mount proc on /proc: Operation not permitted` |
| `unmask=/proc/*` (Podman) | The same for `/proc` only. | `Can't mount proc on /proc: Operation not permitted` |

A system-call filter written for planeter would be narrower than `seccomp=unconfined`. planeter does not ship or test one.

**Measured** on 2026-12-03, on `amd64` and `arm64`: Docker 28.0.4 and rootless Podman 4.9.3 on Ubuntu 24.04 (each option left out in turn;
for the Docker command without a profile, with the host's restriction lifted, as on a host that has none). Rootless Podman 6.2.1, the same
day, on one `amd64` host (CachyOS, kernel 7.3.7): without options and with `seccomp=unconfined` alone the sandbox cannot start; with
`unmask=/proc/*`, alone or beside `seccomp=unconfined` (also as `unmask=ALL`), it can; adding `--cap-add SYS_ADMIN` makes `bwrap` refuse;
and with the command's option an account and a token were made and a repository was created and read. **Not measured:** hosts with
SELinux (Fedora, RHEL), Docker Desktop, rootless Docker, rootful Podman and Kubernetes.

The release workflow starts each image with the Docker options for an Ubuntu host before it publishes it, then makes an account and a
token, creates a repository and reads it (`tools/image-gate/run.sh`).

## Settings

* **`/var/lib/planeter`** (the volume) holds the repositories, the database and, with the setting above, the accepted artifacts. It is the
  record: back it up with the server stopped ([`RELEASING.md`](RELEASING.md), *Deploying*).
* **`PLANETER_TRUSTED_PROXIES`** is required: inside the container the server listens on every address. It is the address your TLS-terminating
  reverse proxy connects from, **as the container sees it**. The three private ranges cover the usual container networks; narrow them to your
  proxy's address. Whoever connects from a trusted address is believed about the client's address, so publish the port on `127.0.0.1` (as
  above) or on a network only the proxy is on.
* **`PLANETER_CONTENT_ORIGIN`** is a **second host name** for raw repository content, served by the same server through your proxy.
* **`PLANETER_ARTIFACT_DIR`** turns on proposals and creating a repository from an archive. `PLANETER_SPOOL_DIR` (artifact fetches) is
  optional; give either its own volume so one cannot fill the other.
* The check at start makes a directory under `TMPDIR` (`/tmp` unless set) and removes it.
* Every setting: `docker run --rm ghcr.io/prikk-vcs/planeter:<version> --help`.

## The first account

The commands run beside the running server (with `podman`, the same):

```sh
docker exec planeter planeter operator account create alice --name "Alice"
docker exec planeter planeter operator token create alice --name first --scope full
```

The token is printed once. Passwords and sign-in providers: [`accounts.md`](accounts.md).
