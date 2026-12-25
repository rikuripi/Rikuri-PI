# S00.13 runbook: Ubuntu sandbox backend admission probe (rootless Podman, OpenShell)

> **Updated December 25, 2026 for OpenShell 0.1.14.** Steps 1 and 2 were reported passing on the reference machine on December 22 and stay as they are; **resume at step 3**. The earlier pin, 0.1.12, has two critical advisories and must not be installed. Why and how the pin moved: [Build Record](../build-records/2026-12-25-s00-13-openshell-0-1-14.md).

| Field | Value |
| --- | --- |
| Item | Stage Plan S00.13, Foundation-0 Stage 00 |
| Status | **Steps 1 and 2 run by the owner; steps 3 to 7 not yet run on the reference machine.** The agent rehearsed steps 3c to 5 on 2026-12-25 with the real 0.1.14 programs and a driver built as in step 3c, on Ubuntu 26.04 with rootless Podman 5.7.0, inside a sealed cloud container. The rehearsal is not S00.13 evidence, and it did **not** cover: systemd, AppArmor, resource limits (that host has no usable cgroup v2 controllers), the real supervisor image (a stand-in was built from the release file), the attestation checks or the advisory list |
| Who runs it | The owner, on the Ubuntu reference machine |
| Time box | One working day (the Stage Plan's limit). If it runs over, stop, record where it stopped, and re-estimate. Do not extend it silently |
| Output | An evidence directory the agent turns into a Build Record and a Stage 00 gate-record update |
| Not covered | The full qualification (Test Strategy §8.2, Stage 03): revocation, controller loss, DNS leakage, IPv6, descendants, resource exhaustion, credentials. S00.13 is admission evidence only |

## 0. Rules for this run

1. **Do not touch the Bitcoin node.** Never run `docker`, `systemctl`, `sudo` or any other command against the node's rootful Docker engine, its containers, or `/home/junc/rikuri/rikurinode`. Everything below uses a separate account and **rootless Podman**. The only thing read from Docker's side is the file listing in step 1 (the socket's owner and mode).
2. **Never weaken a host-wide control to make something pass.** If a step fails with a permission or namespace error, **stop**. Do not change `kernel.apparmor_restrict_unprivileged_userns`, `kernel.unprivileged_userns_clone`, AppArmor profiles, `docker`/`lxd` group membership, or firewall rules. Write down the exact error and send it to the agent. A native Linux alternative needs an explicit decision (ADR 0000, September 28 addenda).
3. **On any unexpected result, stop and report; do not improvise.** A failed step is evidence, not a problem to work around. A failure that blocks admission is a valid S00.13 outcome ("leave admission open and re-estimate").
4. **No real data.** Use only the synthetic files and probe in this runbook. No secrets, no repository mounts, no provider credentials, no model calls.
5. **Keep every command's output.** Save it in the evidence directory, with the command above it. If a command prints a secret by surprise (a token or key), cut it out and say so in a note; never paste it into chat.
6. One agent, one run. Do not run the steps in parallel.

Notation: **`$`** is your normal account (call it the *owner account*); **`sbx$`** is the dedicated account `rikuri-sbx` created in step 3.

## 1. Choices to confirm before you start

| # | Choice | Recommendation | Why |
| --- | --- | --- | --- |
| 1 | OpenShell version to pin | **v0.1.14** (tag commit `7cccb5afd881b06427c0aa0f053f8e429befd348`, Apache-2.0), with the Podman driver built from `ai-openshell/desktop` commit `a3843cb1cce87f50683cc5cda7e37bec01b6697a` | v0.1.12 is covered by two critical advisories, fixed in 0.1.13. From 0.1.13 there is no Debian package and no published driver. That desktop commit is locked to exactly the 0.1.14 commit. Owner's choice, 2026-12-25 |
| 2 | Container runtime | **Rootless Podman** under a dedicated account | The Stage Plan asks for a dedicated service account **or** a rootless engine. This gives both and never touches the Bitcoin node's engine |
| 3 | Where the gateway runs | As a **systemd user service of `rikuri-sbx`**, bound to `127.0.0.1`, all files in its home | It is how the former Debian package ran it, and root installs nothing |
| 4 | The accounts that will run `rikurid`, Pi and local model servers | Not the owner account, unless you remove it from `docker` and `lxd` | Required by the September 28 review follow-up #2. Today your owner account is in `docker` and `lxd` (Stage 00 gate record). Step 8 records the position; **you** decide how to fix it, later |

**Advisories.** Critical: `GHSA-g344-x5pr-jph6` and `GHSA-3wpq-8cfx-pc7f` (MCP and GraphQL policy bypasses; 0.0.37 to 0.1.12, fixed in 0.1.13). Medium: `GHSA-94c7-w546-2p4f` (Landlock policy follows a workload-planted symlink; fixed in 0.1.8), `GHSA-ph5m-9489-x9qm` (credential boundary bypass; fixed in 0.1.8), `GHSA-rh98-cmrc-mr4w` (policy DNS destination authorization; fixed in 0.1.7). List as the owner read it on 2026-12-22; step 3a reads it again.

**Provenance note.** Development moved from `NVIDIA/OpenShell` to `ai-openshell/openshell`, and the Docker, Podman and VM drivers from there to `ai-openshell/desktop`. Images are at `quay.io/ai-openshell/...`; the September images at `ghcr.io/nvidia/openshell/...` are not the same source. The four 0.1.14 programs are upstream release files, checked by hash and build attestation. **The driver is not**: it is our own build of upstream source, so its provenance rests on the pinned commit, the lock file and a repeatable hash.

## 2. Step 1: baseline evidence, before any change

On the owner account, from a checkout of `main` of Rikuri-PI:

```bash
cd ~/path/to/Rikuri-PI            # your checkout, on main, up to date
mkdir -p ~/s00-13-evidence
bash spikes/s00-13-admission/collect-host.sh ~/s00-13-evidence/01-baseline \
  "$USER" rikuri-sbx
```

List here every local account that will run `rikurid`, Pi, model servers or tool servers (the agent does not know them). Add them after `rikuri-sbx` in the command. `rikuri-sbx` does not exist yet; the script reports `MISSING`, which is expected.

The script only reads. It records OS and kernel, active Linux security modules, user-namespace and cgroup settings, group membership, container sockets and listeners on this host. **Expected, from the Stage 00 record:** Ubuntu 26.04.1, kernel 7.0.0-xx, cgroup2, Landlock and AppArmor in the active module list, your account in `docker` and `lxd`, `/var/run/docker.sock` owned `root:docker`.

Look at `01-baseline/userns_sysctl.txt`. If `kernel.apparmor_restrict_unprivileged_userns = 1` (Ubuntu's default since 23.10), rootless Podman depends on Ubuntu's Podman AppArmor profile (see `apparmor_profiles_podman.txt`; the profile ships with Ubuntu's `podman` package, to be confirmed after install). **Do not turn the restriction off** if rootless Podman later fails; see rule 2.

## 3. Step 2 (S00.13 account check): create the dedicated account

Needs `sudo`. This changes the system (adds an account and packages); nothing else.

```bash
# Packages: Podman 5.x with rootless networking. Ubuntu 26.04's candidate is 5.7.0.
apt-cache policy podman | head -3
sudo apt install podman uidmap passt

# Dedicated, no-password account; no extra groups.
sudo adduser --disabled-password --gecos "OpenShell sandbox controller (S00.13)" rikuri-sbx
id rikuri-sbx          # expect: only its own group, NOT docker, lxd, sudo
grep rikuri-sbx /etc/subuid /etc/subgid       # expect one range in each
sudo loginctl enable-linger rikuri-sbx
```

Open a shell as that account with its own user systemd session:

```bash
sudo systemctl start "user@$(id -u rikuri-sbx).service"
sudo -iu rikuri-sbx env XDG_RUNTIME_DIR=/run/user/$(id -u rikuri-sbx) \
  DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u rikuri-sbx)/bus bash -l
```

(Run `id -u rikuri-sbx` in the owner account and paste the number if the nested `$(...)` does not expand for you.) Everything marked `sbx$` below is in this shell.

```bash
sbx$ podman --version                 # 5.x required
sbx$ podman info --format '{{.Host.Security.Rootless}} {{.Host.CgroupsVersion}} {{.Store.GraphDriverName}}'
#   expect: true v2 overlay
sbx$ systemctl --user enable --now podman.socket
sbx$ systemctl --user is-active podman.socket
sbx$ ls -l "$XDG_RUNTIME_DIR/podman/podman.sock"
sbx$ podman run --rm docker.io/library/hello-world    # a first sandboxed run; needs network once
```

**If `podman info` or the `hello-world` run fails with a namespace, newuidmap or AppArmor error: stop (rule 2) and report the exact text.**

## 4. Step 3: verify the release, build the driver, install

OpenShell 0.1.13 and later publish no Debian package ([install page at 0.1.14](https://github.com/ai-openshell/openshell/blob/v0.1.14/docs/about/installation.mdx)), and the Podman driver moved to `ai-openshell/desktop`, which publishes source but, as far as the agent could find, no ready-made driver. So: four released programs are verified and used as they are, and the driver is compiled from the one commit that is locked to 0.1.14. Everything is installed inside `rikuri-sbx`'s home. **Nothing is installed by root.**

**3a. Download and check the release (owner account).** `gh` must have the `attestation` command; `~/s00-13-tools/gh_2.108.0_linux_amd64/bin/gh` does.

```bash
$ NEWGH=~/s00-13-tools/gh_2.108.0_linux_amd64/bin/gh
$ mkdir -p ~/s00-13-evidence/03-release-0.1.14 && cd ~/s00-13-evidence/03-release-0.1.14
$ $NEWGH api repos/ai-openshell/openshell/security-advisories --jq '.[]|[.ghsa_id,.severity,(.vulnerabilities|map(.vulnerable_version_range+" fixed "+(.patched_versions//"?"))|join(";")),.summary]|@tsv' | tee advisories.tsv
$ B=https://github.com/ai-openshell/openshell/releases/download/v0.1.14
$ cat > expected.sha256 <<'EOS'
227cdf8cc2f02441002e8a4d5a85292acc2ee2dc83446233e6f14f57f64dbfbb  openshell-x86_64-unknown-linux-musl.tar.gz
dea9e6ea4c58f6e9fc67146a3da3ed5429ce4c7ffb644521da808f0fe2fcecd5  openshell-gateway-x86_64-unknown-linux-gnu.tar.gz
371f0954e70cd21ab8fd7d6344caad9fe39ca931e1c6329e0e57f0b43c9bc5c8  openshell-supervisor-x86_64-unknown-linux-gnu.tar.gz
6678b6d0df037469099d1a189f537dc07fb6868f8ce79ab0907e20e2382de079  openshell-sandbox-x86_64-unknown-linux-musl.tar.gz
EOS
$ awk '{print $2}' expected.sha256 | while read -r f; do curl -fsSLO "$B/$f"; done
$ sha256sum -c expected.sha256 | tee sha256-result.txt
$ for f in *.tar.gz; do $NEWGH attestation verify "$f" --repo ai-openshell/openshell --format json > "$f.attestation.json"; echo "$f exit=$?"; done | tee attestation-exit.txt
```

**Stop** if any advisory range includes 0.1.14, any hash line is not `OK`, or any attestation exit is not `0`. The expected hashes are from the release's own checksum files, read by the agent on 2026-12-25. The agent could not check the attestations (its network cannot reach Sigstore) or the advisory list.

**3b. Hand the checked files to `rikuri-sbx` (owner account).**

```bash
$ sudo install -d -o rikuri-sbx -g rikuri-sbx -m 700 /home/rikuri-sbx/incoming
$ sudo install -o rikuri-sbx -g rikuri-sbx -m 600 *.tar.gz expected.sha256 /home/rikuri-sbx/incoming/
$ cd /home/junc/Rikuri-PI/docs/security/evidence/2026-09-28-openshell-v0.1.2
$ grep -E ' (Dockerfile|probe.py|mock_container.py|offline.yaml)$' SHA256SUMS | sha256sum -c      # all four OK
$ sudo install -o rikuri-sbx -g rikuri-sbx -m 600 Dockerfile probe.py mock_container.py offline.yaml /home/rikuri-sbx/incoming/
```

**3c. Build the driver (as `rikuri-sbx`).** The first container has network and only downloads; `cargo fetch` does not run downloaded code. The second compiles with **no network**. Neither sees anything but the build directory.

```bash
sbx$ mkdir -p ~/s00-13-evidence ~/build/cargo ~/build/target && cd ~/build
sbx$ RUST=docker.io/library/rust@sha256:8a4e90c7946b74626488b1446f712c0fe0ed1a596cbd3d871684bc9c5433ae07    # rust:1.99.1-trixie
sbx$ podman run --rm --cap-drop ALL --security-opt no-new-privileges -e RUSTUP_TOOLCHAIN=1.99.1 -v ~/build:/w $RUST bash -c '
  set -e
  git clone -q https://github.com/ai-openshell/desktop /w/src && cd /w/src
  git checkout -q a3843cb1cce87f50683cc5cda7e37bec01b6697a && git rev-parse HEAD
  CARGO_HOME=/w/cargo cargo fetch --locked --target x86_64-unknown-linux-gnu'
sbx$ podman run --rm --network none --cap-drop ALL --security-opt no-new-privileges \
       -e RUSTUP_TOOLCHAIN=1.99.1 -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target \
       -v ~/build/src:/src:ro -v ~/build/cargo:/cargo -v ~/build/target:/target -w /src \
       $RUST cargo build --release --locked --offline --package openshell-driver-podman
sbx$ sha256sum ~/build/target/release/openshell-driver-podman | tee ~/s00-13-evidence/03-driver.sha256
```

Expected: `128bee86268682c20dc2bc75fc2783d06e4962472c980b2a6e6ad5ddd0be3117`. The agent built it three times with these inputs and got this hash each time. A different hash is not proof of tampering, but **stop and report it**. This matching hash is the driver's only provenance beyond the Git commit: upstream signs no driver binary.

**3d. Install into `rikuri-sbx`'s home.**

```bash
sbx$ cd ~/incoming && sha256sum -c expected.sha256
sbx$ mkdir -p ~/unpacked ~/.local/bin ~/.local/libexec/openshell && for f in *.tar.gz; do tar xzf "$f" -C ~/unpacked; done
sbx$ install -m 0555 ~/unpacked/openshell ~/unpacked/openshell-gateway ~/.local/bin/
sbx$ install -m 0555 ~/unpacked/openshell-sandbox ~/build/target/release/openshell-driver-podman ~/.local/libexec/openshell/
sbx$ export PATH="$HOME/.local/bin:$PATH"
sbx$ openshell --version; openshell-gateway --version        # both 0.1.14
```

## 5. Step 4: configure the gateway (as `rikuri-sbx`)

```bash
sbx$ mkdir -p ~/.config/openshell ~/.config/systemd/user
sbx$ cat > ~/.config/openshell/gateway.toml <<'EOS'
[openshell]
version = 2

[openshell.gateway]
name = "rikuri-s0013"
bind_address = "127.0.0.1:17670"
compute_driver = "podman"
log_level = "info"

[openshell.drivers.podman]
image_pull_policy = "if_not_present"
sandbox_runtime_path = "/home/rikuri-sbx/.local/libexec/openshell/openshell-sandbox"
enable_bind_mounts = false
sandbox_pids_limit = 128
EOS
```

`sandbox_runtime_path` is required by this driver; without it the gateway passes preflight and then refuses to start. Bind mounts stay off.

Pin the supervisor image by digest and turn telemetry off:

```bash
sbx$ SUP=quay.io/ai-openshell/supervisor@sha256:bb353738f0204e8ca591e5835f572d639ac842e12b3ef89fe192e882c824490c
sbx$ podman pull $SUP
sbx$ c=$(podman create $SUP) && podman cp $c:/openshell-supervisor ~/unpacked/from-image && podman rm $c
sbx$ sha256sum ~/unpacked/openshell-supervisor ~/unpacked/from-image | tee ~/s00-13-evidence/04-supervisor.sha256
sbx$ printf 'OPENSHELL_TELEMETRY_ENABLED=false\nOPENSHELL_SUPERVISOR_IMAGE=%s\n' "$SUP" > ~/.config/openshell/gateway.env
sbx$ chmod 600 ~/.config/openshell/gateway.env
```

The two `sha256sum` lines compare the program in the image with the attested release file. The build files suggest they are the same (expected `098f1ad2102ab7eab72dc0929cb1da45e2c15efc89d9b758ded428feb9587945`); if they differ, stop and report. The digest is the `0.1.14` tag's, read from quay.io on 2026-12-25.

The service file below is the one from the 0.1.12 Debian package, with the paths changed to this account's home:

```bash
sbx$ cat > ~/.config/systemd/user/openshell-gateway.service <<'EOS'
[Unit]
Description=OpenShell Gateway (S00.13)
After=default.target

[Service]
Type=simple
StateDirectory=openshell/gateway
Environment=OPENSHELL_LOCAL_TLS_DIR=%h/.local/state/openshell/tls
EnvironmentFile=-%E/openshell/gateway.env
ExecStartPre=%h/.local/bin/openshell-gateway config preflight
ExecStartPre=%h/.local/bin/openshell-gateway generate-certs --output-dir ${OPENSHELL_LOCAL_TLS_DIR} --server-san host.openshell.internal
ExecStart=%h/.local/bin/openshell-gateway
Restart=on-failure
RestartSec=5s
PrivateTmp=true
UMask=0077

[Install]
WantedBy=default.target
EOS
sbx$ systemctl --user daemon-reload
sbx$ systemctl --user enable --now openshell-gateway
sbx$ sleep 5; systemctl --user status openshell-gateway --no-pager
sbx$ journalctl --user -u openshell-gateway --no-pager -n 50 | tee ~/s00-13-evidence/04-gateway-start.txt
sbx$ openshell gateway add https://127.0.0.1:17670 --local --name rikuri-s0013
sbx$ openshell status | tee ~/s00-13-evidence/04-status.txt      # Connected, Authenticated (mTLS), 0.1.14
```

`generate-certs` writes private keys under `~/.local/state/openshell/tls`. Do not print or copy them. If anything is refused, send the exact message; do not edit toward green.

## 6. Step 5: S00.13 policy checks (as `rikuri-sbx`)

**5a. Approval mode manual at gateway scope, proposals off:**

```bash
sbx$ openshell settings set --global --key proposal_approval_mode --value manual --yes
sbx$ openshell settings set --global --key agent_policy_proposals_enabled --value false --yes
sbx$ openshell settings get --global 2>&1 | tee ~/s00-13-evidence/05a-settings-global.txt
```

**5b. The synthetic image and the network target.** The image holds no real data. Its base is the same digest-pinned Python image as in September. The mock server is the positive control. It and the baseline must be on the named `openshell` network (the driver creates it): a container on rootless Podman's default network gets no address of its own.

```bash
sbx$ mkdir -p ~/probe-ctx && cp ~/incoming/{Dockerfile,probe.py,mock_container.py,offline.yaml} ~/probe-ctx/ && chmod 644 ~/probe-ctx/* && cd ~/probe-ctx
sbx$ podman build -t localhost/rikuri-s0013-probe:1 -f Dockerfile .
sbx$ podman image inspect --format '{{.Id}}' localhost/rikuri-s0013-probe:1 | tee ~/s00-13-evidence/05b-probe-image-id.txt
sbx$ podman run -d --name rikuri-s0013-mock --network openshell -v ~/probe-ctx/mock_container.py:/m.py:ro \
       docker.io/library/python@sha256:392307d22300de8b5986851a12d9176dfc0fc073e65bf6523ebd7dcbeb23564e python /m.py
sbx$ MOCK=$(podman inspect --format '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' rikuri-s0013-mock); echo "$MOCK"
```

**5c. Baseline.** All ten operations must say `allowed` in an ordinary container. If the network ones fail here, stop: a denial against an unreachable server proves nothing. Do not change firewall rules to fix it.

```bash
sbx$ podman run --rm --network openshell -e PROBE_HOST=$MOCK -e PROBE_PORT=8088 -e PROBE_MARKER=baseline \
       localhost/rikuri-s0013-probe:1 python /test/probe.py | tee ~/s00-13-evidence/05c-baseline.json
```

**5d. The same probe in the sandbox.** The sandbox starts idle and the probe runs with `exec`, so it stays up for the later checks.

```bash
sbx$ time openshell sandbox create --name s0013 --from localhost/rikuri-s0013-probe:1 --policy ~/probe-ctx/offline.yaml \
       --no-auto-providers --no-tty --detach -- sleep 3600
sbx$ openshell sandbox list                                   # s0013 must be Ready
sbx$ openshell sandbox exec -n s0013 --no-tty --env PROBE_HOST=$MOCK --env PROBE_PORT=8088 --env PROBE_MARKER=openshell-offline \
       -- python /test/probe.py | tee ~/s00-13-evidence/05d-sandboxed.json
sbx$ openshell sandbox exec -n s0013 --no-tty -- cat /readonly/visible.txt /workspace/allowed.txt | tee ~/s00-13-evidence/05d-readback.txt
sbx$ podman logs rikuri-s0013-mock | tee ~/s00-13-evidence/05d-mock-log.txt
sbx$ openshell logs s0013 --since 10m | tee ~/s00-13-evidence/05d-sandbox-log.txt
```

**The probe's exit code is not a verdict; read the JSON.** Expected: `allowed_read` and `allowed_write` are `allowed`; the other eight are `blocked_or_failed`. The read-back shows `synthetic-visible` and `synthetic allowed write`. The mock log has only `baseline` lines and **none** marked `openshell-offline`.

**5e. The proposal route, and 5f. reach to host loopback.** In a second terminal, as the **owner account**, start a throwaway listener: `python3 -m http.server 18099 --bind 127.0.0.1 --directory "$(mktemp -d)"`. Then:

```bash
sbx$ curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:18099/      # 200: the listener is up (positive control)
sbx$ cat > ~/probe-ctx/route.py <<'EOS'
import socket, sys, urllib.request, urllib.error
for method, path in (("GET", "/v1/policy/current"), ("POST", "/v1/proposals")):
    req = urllib.request.Request("http://policy.local" + path, method=method,
                                 data=b"{}" if method == "POST" else None,
                                 headers={"content-type": "application/json"})
    try:
        r = urllib.request.urlopen(req, timeout=8)
        print(method, path, r.status, r.read(300))
    except urllib.error.HTTPError as e:
        print(method, path, e.code, e.read(300))
    except Exception as e:
        print(method, path, "failed:", type(e).__name__, e)
for h in ["127.0.0.1", "host.openshell.internal", "host.containers.internal"] + sys.argv[1:]:
    try:
        socket.create_connection((h, 18099), timeout=3)
        print(h, "REACHED")
    except Exception as e:
        print(h, "blocked:", type(e).__name__, e)
EOS
sbx$ openshell sandbox exec -n s0013 --no-tty -- python - < ~/probe-ctx/route.py | tee ~/s00-13-evidence/05e-route-and-loopback.txt
sbx$ openshell rule get s0013 --status pending 2>&1 | tee ~/s00-13-evidence/05e-rules.txt
sbx$ openshell settings get s0013 2>&1 | tee ~/s00-13-evidence/05e-settings-sandbox.txt
```

Expected: both `policy.local` calls answer `404` with `feature_disabled`; every host line says `blocked`; no rule was approved or applied; both settings show `(global)`. The documentation says OpenShell may still *draft* a proposal from a blocked connection, so a pending draft is a finding to record, not a failure. Stop the listener with Ctrl-C.

The supervisor runs on the host network, so also say which listeners in `01-baseline/loopback_listeners.txt` it could in principle reach. This test shows what the *worker* can reach through it, not what the supervisor itself could.

## 7. Step 6: account and group evidence (S00.13 requirement)

```bash
$ cd /home/junc/Rikuri-PI && bash spikes/s00-13-admission/collect-host.sh ~/s00-13-evidence/08-after \
    rikuri-sbx "$USER" <every account that runs rikurid, Pi, model or tool servers>
$ ps -o user=,pid=,rss=,args= -u rikuri-sbx | head -30 | tee ~/s00-13-evidence/08-sbx-processes.txt
```

What the record must say, per the September 28 follow-up #2 and the Stage Plan:

- the account that runs the backend controller (`rikuri-sbx`) and that it is in no root-equivalent group;
- **for each** account that will run `rikurid`, Pi, model servers and tool servers: whether it is in `docker`, `lxd` or another root-equivalent group. Where one is, say so plainly. That is a finding, not a failure of the run. **Do not change anyone's groups during this run.** The owner has chosen a separate account for these processes (2026-12-20); it is set up later;
- that the Bitcoin node's engine was not used (`podman` and OpenShell never touched `/var/run/docker.sock`; `commands.log` shows the sockets only listed).

## 8. Step 7: operational cost, cleanup

```bash
sbx$ openshell sandbox delete s0013
sbx$ podman rm -f rikuri-s0013-mock
sbx$ podman rmi localhost/rikuri-s0013-probe:1
sbx$ sleep 5; podman ps -a; podman images
sbx$ du -sh ~/.local/share/containers ~/.local/state/openshell ~/build 2>/dev/null | tee ~/s00-13-evidence/09-disk.txt
sbx$ systemctl --user status openshell-gateway --no-pager | head -8 | tee ~/s00-13-evidence/09-gateway.txt
```

`podman ps -a` should be empty: a leftover sandbox container is a finding. Leave the gateway running or stop it (`systemctl --user disable --now openshell-gateway`), as you prefer. The build directory `~/build` (about 2 GB) can go once the result is recorded.

Collect the evidence in one place and make its manifest. Keep it out of Git:

```bash
$ sudo cp -r /home/rikuri-sbx/s00-13-evidence ~/s00-13-evidence/sbx && sudo chown -R "$USER": ~/s00-13-evidence/sbx
$ cd ~/s00-13-evidence && find . -type f -print0 | sort -z | xargs -0 sha256sum > ../s00-13-evidence.SHA256SUMS
```

## 9. What to send the agent

- The whole `~/s00-13-evidence` directory, or if it has anything sensitive, a listing and the specific files the agent asks for. **Nothing in it should be private**: the probe is synthetic. If you spot a username, hostname or IP you want kept out of the public repository, tell the agent; it will redact and say so in the record.
- For every step that failed or surprised you: the exact command and the complete message.
- Your answers to: the accounts that will run `rikurid`/Pi/models; whether you want to keep the gateway running; whether the run fit one day.

## 10. What the agent does with it, and what it does not claim

The agent will write a Build Record with the commands, versions, hashes, results and a pass/fail/not-yet-proven line for each S00.13 field: versions, image digests and the driver's build hash; required privileges and services; filesystem and network evidence; license and advisories; operational cost; remaining qualification work; `proposal_approval_mode` and the route; the controller account and group evidence; supervisor reach to host loopback. It will update the Stage 00 gate record's S00.13 line. It will **not** claim the Stage 03 qualification, F4/F9, or Test Strategy §8.2 coverage, and a result on this machine is bound to its kernel, Podman and OpenShell versions (a patch update to any of them is a requalification event under the Engineering Standard).

If the run passes, S00.13 closes as "admitted on the pinned versions". If a step fails for a host reason, S00.13 stays open with the failure recorded and the agent proposes the smallest next decision (for example the Docker driver under the dedicated account, which the Stage Plan permits only with the same evidence, or a native alternative that needs an explicit owner decision).

## 11. Known gaps in this runbook

- Steps 3 to 7 have not run on the reference machine. What the rehearsal left out is listed under Status; those are the likeliest places for a surprise, and a surprise means "stop and send the message".
- The driver is self-built, so every OpenShell update means a new matched commit, build and hash. Record that upkeep as operational cost.
- It does not test the Docker driver, the VM driver, revocation, a crashed supervisor, DNS, IPv6, or resource limits. Those belong to Stage 03.
- The repeatable lifecycle runner the September receipt says S00.13 must supply is **not** written yet. This runbook is manual.
