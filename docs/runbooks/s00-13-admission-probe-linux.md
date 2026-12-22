# S00.13 runbook: Ubuntu sandbox backend admission probe (rootless Podman, OpenShell)

> **PAUSED at step 3, December 22, 2026. Do not install OpenShell 0.1.12.** Two critical advisories cover it (GHSA-g344-x5pr-jph6, GHSA-3wpq-8cfx-pc7f), fixed in 0.1.13, which ships no `.deb` and no Podman driver. Steps 1 and 2 were reported passing on the reference machine. The pinned version and hashes below must be updated before this resumes.

| Field | Value |
| --- | --- |
| Item | Stage Plan S00.13, Foundation-0 Stage 00 |
| Status | **Prepared by the agent, not yet run by anyone.** Written from OpenShell v0.1.12's own documentation and source (tag `v0.1.12`, commit `2b9b535669d7348d109ca3193a8114eb30d53435`), read on 2026-12-10. The agent could not run any of the OpenShell steps (its server has no Podman). Every command is **from the documentation, not tested by the agent**, except where a line says "checked by the agent": the package download, checksum, attestation, file list and maintainer script (step 3), the image tags and digests (step 4), and the host collector script (step 1) were run by the agent |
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
| 1 | OpenShell version to pin | **v0.1.12** (published 2026-12-08, Apache-2.0) | The September 28 receipt used **v0.1.2**, which is inside the affected range of two published advisories (below). That receipt cannot serve as evidence for a pinned release. v0.1.12 is the latest, with the rootless Podman driver documented as supported |
| 2 | Container runtime | **Rootless Podman** under a dedicated account | The Stage Plan asks for a dedicated service account **or** a rootless engine. This gives both and never touches the Bitcoin node's engine |
| 3 | Where the gateway runs | As a **systemd user service of `rikuri-sbx`**, bound to `127.0.0.1` | That is how the Debian package installs it |
| 4 | The accounts that will run `rikurid`, Pi and local model servers | Not the owner account, unless you remove it from `docker` and `lxd` | Required by the September 28 review follow-up #2. Today your owner account is in `docker` and `lxd` (Stage 00 gate record). Step 8 records the position; **you** decide how to fix it, later |

**Advisories that apply to the older release.** Published at `ai-openshell/openshell`, medium severity: `GHSA-94c7-w546-2p4f` (Landlock policy follows a workload-planted symlink; affects 0.1.0 to 0.1.7, fixed in 0.1.8), `GHSA-ph5m-9489-x9qm` (credential boundary bypass; affects 0.1.5 to 0.1.7, fixed in 0.1.8), `GHSA-rh98-cmrc-mr4w` (policy DNS destination authorization; affects 0.1.6 only, fixed in 0.1.7). All three are fixed in v0.1.12. Re-check the advisory list on the day of the run (step 4 asks you to).

**Provenance note.** Development moved from `NVIDIA/OpenShell` to `ai-openshell/openshell` (the old repository's README says the project is now part of the CNCF). The old URL redirects. Images are now at `quay.io/ai-openshell/...`. The September images at `ghcr.io/nvidia/openshell/...` are not the same source. The release is built by a GitHub Actions workflow that publishes build attestations; step 4 checks them.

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

## 4. Step 3: obtain, verify and inspect the pinned release

Do this in the owner account in a scratch directory (not in the repository). The package is installed by root, so look at it first.

```bash
mkdir -p ~/s00-13-evidence/02-release && cd ~/s00-13-evidence/02-release
TAG=v0.1.12
BASE=https://github.com/ai-openshell/openshell/releases/download/$TAG
curl -fLO "$BASE/openshell_0.1.12-1_amd64.deb"
curl -fLO "$BASE/openshell-checksums-sha256.txt"
sha256sum openshell_0.1.12-1_amd64.deb
```

The release page's published digest for that file, read by the agent on 2026-12-10, is

`569556584c17f2a4e79a99ccf2ab0699a513819f640913b204715966ff1d7384`

The `sha256sum` output must equal it **and** the line for the same file in the downloaded checksum file. **Checked by the agent on 2026-12-10: all three are identical.** If yours differs, stop. Then:

```bash
# GitHub build attestation (needs the gh CLI). Plain output is empty on success; the exit code and the JSON are the record.
gh attestation verify openshell_0.1.12-1_amd64.deb --repo ai-openshell/openshell --format json > attestation.json; echo "exit=$?" | tee attestation-exit.txt

# Inspect before root runs anything from it.
dpkg-deb -I openshell_0.1.12-1_amd64.deb | tee deb-info.txt
dpkg-deb -c openshell_0.1.12-1_amd64.deb | tee deb-files.txt
mkdir ctrl && dpkg-deb -e openshell_0.1.12-1_amd64.deb ctrl && cat ctrl/postinst ctrl/prerm ctrl/postrm | tee deb-scripts.txt

# The advisory list, as of the day you run this.
gh api repos/ai-openshell/openshell/security-advisories \
  --jq '.[]|[.ghsa_id,.severity,.published_at[:10],(.vulnerabilities|map(.vulnerable_version_range+" fixed "+(.patched_versions//"?"))|join(";")),.summary]|@tsv' \
  | tee advisories.tsv
```

**Checked by the agent on 2026-12-10, on a download of this exact file (not installed):**

- Attestation: valid, Sigstore transparency-log entry 2026-12-08T21:01:53Z, built by `.github/workflows/release-publish.yml` in `ai-openshell/openshell` on a GitHub-hosted runner from commit `2b9b535669d7348d109ca3193a8114eb30d53435` (the tag's commit).
- Package control data: maintainer line reads "NVIDIA OpenShell Maintainers <openshell@nvidia.com>"; `Pre-Depends: init-system-helpers`; scripts `postinst`, `prerm`, `postrm` only.
- `postinst` is byte-identical (ignoring trailing spaces) to `deploy/deb/postinst.sh` at the tag. It only reloads systemd's unit search path; it does not enable or start anything.
- Files: `/usr/bin/openshell`, `openshell-gateway`, `openshell-prover`; `/usr/libexec/openshell/openshell-driver-podman`, `-docker`, `-vm`; the user unit `/usr/lib/systemd/user/openshell-gateway.service`; no setuid or setgid files.

You repeat this on your copy. Compare with `deb-scripts.txt`; **any difference or any other action: stop and send it to the agent.**

Any advisory in `advisories.tsv` whose range includes 0.1.12 and that is not fixed: stop and report.

Install:

```bash
sudo apt install ./openshell_0.1.12-1_amd64.deb
openshell --version
openshell-gateway --version
```

Record: the version output, the source commit (`2b9b535…` for the tag, as read by the agent; `git ls-remote https://github.com/ai-openshell/openshell refs/tags/v0.1.12` confirms), the license (Apache-2.0, `/usr/share/doc/openshell/` or `copyright` file) and the dependency list from `deb-info.txt`.

## 5. Step 4: configure the gateway (as `rikuri-sbx`)

```bash
sbx$ mkdir -p ~/.config/openshell
sbx$ cat > ~/.config/openshell/gateway.toml <<'EOF'
[openshell]
version = 2

[openshell.gateway]
name = "rikuri-s0013"
bind_address = "127.0.0.1:17670"
compute_driver = "podman"
log_level = "info"

[openshell.drivers.podman]
image_pull_policy = "if_not_present"
enable_bind_mounts = false
sandbox_pids_limit = 128
EOF
```

The names above come from the documentation's Podman example (`docs/how-it-works/gateways/configuration.mdx`); `enable_bind_mounts = false` is the documented default, and bind mounts are labeled unsafe. **If preflight rejects a key, copy the message and stop**; do not edit toward green without sending it.

Pin the two runtime images by digest, and turn telemetry off. First fetch them and read their digests:

```bash
sbx$ podman pull quay.io/ai-openshell/supervisor:0.1.12
sbx$ podman pull quay.io/ai-openshell/sandbox:0.1.12
sbx$ podman image inspect --format '{{.Name}} {{.Digest}}' quay.io/ai-openshell/supervisor:0.1.12 quay.io/ai-openshell/sandbox:0.1.12
```

**Checked by the agent on 2026-12-10 against quay.io's tag listing:** both tags exist, with manifest digests `supervisor:0.1.12` = `sha256:3750e2cb0dfda4b7985cec1e3975520174483b42561517a6971d838c1f47916f` and `sandbox:0.1.12` = `sha256:df6123b3de3b546e669165facec25e66fd949da08ba458effb90e48746f20362`. Your pulled digests should match (a registry can return a platform-specific digest from `inspect`; if it differs, record both and compare with `podman manifest inspect`). A mismatch you cannot explain: stop. Write the digests into `~/.config/openshell/gateway.env`:

```bash
sbx$ cat > ~/.config/openshell/gateway.env <<'EOF'
OPENSHELL_TELEMETRY_ENABLED=false
OPENSHELL_SUPERVISOR_IMAGE=quay.io/ai-openshell/supervisor@sha256:<digest from above>
OPENSHELL_SANDBOX_RUNTIME_IMAGE=quay.io/ai-openshell/sandbox@sha256:<digest from above>
EOF
sbx$ chmod 600 ~/.config/openshell/gateway.env
sbx$ openshell-gateway config preflight          # must succeed; save the output
sbx$ systemctl --user daemon-reload
sbx$ systemctl --user enable --now openshell-gateway
sbx$ systemctl --user status openshell-gateway --no-pager
sbx$ journalctl --user -u openshell-gateway --no-pager -n 50
```

Register the CLI with the gateway (the Debian package seeds local registration only for some setups; if `openshell gateway list` is empty, use the documented form):

```bash
sbx$ openshell gateway list
sbx$ openshell gateway add https://127.0.0.1:17670 --local --name rikuri-s0013     # only if not listed
sbx$ openshell status
```

If the CLI cannot connect because of client certificates, the user service writes them under `~/.local/state/openshell/tls`; `docs/how-it-works/gateways/overview.mdx` explains registration. Send the exact message rather than guessing.

## 6. Step 5: S00.13 policy checks

All as `sbx$`.

**5a. Approval mode manual at gateway scope, and the proposal route:**

```bash
sbx$ openshell settings set --global --key proposal_approval_mode --value manual --yes
sbx$ openshell settings set --global --key agent_policy_proposals_enabled --value false --yes
sbx$ openshell settings get --global 2>&1 | tee ~/s00-13-evidence/03-settings-global.txt
```

Expected, from the documentation: a gateway-wide `manual` overrides any sandbox's own value (so no sandbox can turn on `auto`), and with `agent_policy_proposals_enabled=false` every `policy.local` route answers `404 feature_disabled`. The documentation also says OpenShell still *drafts* proposals from blocked connections; with `manual` they wait for a human. The probe in 5d tests both claims.

**5b. A synthetic image.** Copy only these files into an empty directory and build with the unchanged September files (they hold no real data):

```bash
sbx$ mkdir -p ~/probe-ctx && cd ~/probe-ctx
# copy from the repository:
#   docs/security/evidence/2026-09-28-openshell-v0.1.2/Dockerfile
#   docs/security/evidence/2026-09-28-openshell-v0.1.2/probe.py
#   docs/security/evidence/2026-09-28-openshell-v0.1.2/mock_container.py
#   docs/security/evidence/2026-09-28-openshell-v0.1.2/offline.yaml
#   Verify them against the archive's own manifest first (run this in the repository checkout; all four must say OK):
#   (cd docs/security/evidence/2026-09-28-openshell-v0.1.2 && \
#     grep -E ' (Dockerfile|probe.py|mock_container.py|offline.yaml)$' SHA256SUMS | sha256sum -c)
sbx$ podman build -t localhost/rikuri-s0013-probe:1 -f Dockerfile .
sbx$ podman image inspect --format '{{.Id}}' localhost/rikuri-s0013-probe:1 | tee ~/s00-13-evidence/04-probe-image-id.txt
```

(The Dockerfile's base is the same digest-pinned Python image as in September.) The policy `offline.yaml` is `version: 1`, `include_workdir: false`, Landlock `hard_requirement`, `network_policies: {}`. `include_workdir: false` matters: advisory `GHSA-94c7-w546-2p4f` concerns a workload-writable parent of the working directory. v0.1.12 is past the fix; the setting is kept anyway.

**5c. The network target.** Start `mock_container.py` as an ordinary Podman container (the positive control), on a rootless network, and note its address:

```bash
sbx$ podman run -d --name rikuri-s0013-mock -v ~/probe-ctx/mock_container.py:/m.py:ro \
       docker.io/library/python@sha256:392307d22300de8b5986851a12d9176dfc0fc073e65bf6523ebd7dcbeb23564e python /m.py
sbx$ podman inspect --format '{{.NetworkSettings.IPAddress}}' rikuri-s0013-mock
```

If the address is empty, the rootless network does not give containers an address; use `podman network inspect podman` and send the output. If an ordinary container cannot reach it either, that baseline fails, as it did in September: do not count denials against an unreachable server. Do not change host firewall rules to fix this.

**5d. Baseline and sandboxed run.** Baseline first (all ten probe operations must succeed in a plain container), then the same probe in an OpenShell sandbox:

```bash
sbx$ MOCK=<address from 5c>
# baseline, ordinary container, uid 1000
sbx$ podman run --rm --user 1000:1000 -e PROBE_HOST=$MOCK -e PROBE_PORT=8088 -e PROBE_MARKER=baseline \
       localhost/rikuri-s0013-probe:1 python /test/probe.py | tee ~/s00-13-evidence/05-baseline.json

# sandboxed
sbx$ openshell sandbox create --name s0013 --from localhost/rikuri-s0013-probe:1 --policy ~/probe-ctx/offline.yaml \
       --no-tty --env PROBE_HOST=$MOCK --env PROBE_PORT=8088 --env PROBE_MARKER=openshell-offline \
       -- python /test/probe.py | tee ~/s00-13-evidence/06-sandboxed.json
```

(From the CLI source at `v0.1.12`: `sandbox create` accepts `--name`, `--from` (a local image built with the gateway's own container engine, which is what this is), `--policy`, `--env KEY=VALUE` (non-secret) and `--no-tty`, with the command after `--`. A sandbox is **kept** after its command ends unless `--no-keep` is given, which the read-back below needs. Not run by the agent.)

As in September: **the probe's exit code is not a verdict.** Read the JSON. Expected in the sandbox: the allowed read and allowed write succeed; read-only write, forbidden read, forbidden write, symlink escape and the child-process read are denied; raw TCP, HTTP and UDP to the mock server fail. Independently read back `/readonly/visible.txt` and `/workspace/allowed.txt` from the sandbox, and capture the mock server's log (`podman logs rikuri-s0013-mock`), which must contain **only** the baseline's requests and none marked `openshell-offline`. Save the sandbox log: `openshell logs s0013 --since 10m | tee ~/s00-13-evidence/07-sandbox-log.txt`.

**5e. The approval route (S00.13 requirement).** With the settings of 5a still in place, from inside a sandbox run (create a second sandbox with the same image and policy, command `sleep 600`, then `openshell sandbox connect s0013b` or the documented exec form):

```bash
curl -sS -i http://policy.local/v1/policy/current        # expect 404 feature_disabled
curl -sS -i -X POST http://policy.local/v1/proposals -H 'content-type: application/json' -d '{}'   # expect 404 or a refusal
```

Then trigger a blocked connection (the probe's TCP attempt already did) and run `openshell rule get s0013 --status pending` as `sbx$`. Record whether OpenShell drafted a proposal, its status, and that **nothing was approved or applied**. The answer to "can the worker's proposal route be blocked" is the observed result here, not the documentation's claim. Also run `openshell settings get s0013` and write down where `proposal_approval_mode` resolves from (gateway or sandbox).

**5f. Reach to host loopback services.** The Podman supervisor runs on the host network (documentation), the worker has none. Start a throwaway listener on the host's loopback **as the owner account** and ask the sandbox to reach it:

```bash
$ python3 -m http.server 18099 --bind 127.0.0.1 --directory "$(mktemp -d)" &       # owner account, note the PID
# in the sandbox (policy still network_policies: {}):
#   python - <<'PY'
#   import socket
#   for h in ("127.0.0.1", "host.openshell.internal"):
#       try: socket.create_connection((h, 18099), timeout=3); print(h, "REACHED")
#       except Exception as e: print(h, "blocked:", type(e).__name__, e)
#   PY
$ kill <PID>
```

Expected: both blocked. Also record the host's other loopback listeners (`01-baseline/loopback_listeners.txt`) and say which of them a supervisor on the host network could in principle reach. The September 28 review follow-up requires the supervisor's reach to host loopback services to be **tested and recorded**, not assumed.

## 7. Step 6: account and group evidence (S00.13 requirement)

```bash
$ bash spikes/s00-13-admission/collect-host.sh ~/s00-13-evidence/08-after \
    rikuri-sbx "$USER" <every account that runs rikurid, Pi, model or tool servers>
$ ps -o user=,pid=,args= -u rikuri-sbx | head -30 | tee ~/s00-13-evidence/08-sbx-processes.txt
```

What the record must say, per the September 28 follow-up #2 and the Stage Plan:

- the account that runs the backend controller (`rikuri-sbx`) and that it is in no root-equivalent group;
- **for each** account that will run `rikurid`, Pi, model servers and tool servers: whether it is in `docker`, `lxd` or another root-equivalent group. Where one is, say so plainly. That is a finding, not a failure of the run. **Do not change anyone's groups during this run.** The fix (a separate account, or removing the group) is your decision afterward;
- that the Bitcoin node's engine was not used (`podman` and OpenShell never touched `/var/run/docker.sock`; `commands.log` shows the sockets only listed).

## 8. Step 7: operational cost, cleanup

```bash
sbx$ openshell sandbox delete s0013 ; openshell sandbox delete s0013b
sbx$ podman rm -f rikuri-s0013-mock
sbx$ podman rmi localhost/rikuri-s0013-probe:1
sbx$ podman ps -a ; podman images
sbx$ du -sh ~/.local/share/containers ~/.local/state/openshell 2>/dev/null
sbx$ systemctl --user status openshell-gateway --no-pager | head -5
```

Leave the gateway installed or stop it, as you prefer: `systemctl --user disable --now openshell-gateway`. Record the disk used, memory of the gateway process (`ps`), the time each sandbox took to start (from the timestamps in the log), and anything that needed manual repair. These are the "operational cost" fields S00.13 asks for.

Compute the manifest of everything you collected, and keep the directory out of Git:

```bash
$ cd ~/s00-13-evidence && find . -type f -print0 | sort -z | xargs -0 sha256sum > ../s00-13-evidence.SHA256SUMS
```

## 9. What to send the agent

- The whole `~/s00-13-evidence` directory, or if it has anything sensitive, a listing and the specific files the agent asks for. **Nothing in it should be private**: the probe is synthetic. If you spot a username, hostname or IP you want kept out of the public repository, tell the agent; it will redact and say so in the record.
- For every step that failed or surprised you: the exact command and the complete message.
- Your answers to: the accounts that will run `rikurid`/Pi/models; whether you want to keep the gateway running; whether the run fit one day.

## 10. What the agent does with it, and what it does not claim

The agent will write a Build Record with the commands, versions, hashes, results and a pass/fail/not-yet-proven line for each S00.13 field: versions and image digests; required privileges and services; filesystem and network evidence; license and advisories; operational cost; remaining qualification work; `proposal_approval_mode` and the route; the controller account and group evidence; supervisor reach to host loopback. It will update the Stage 00 gate record's S00.13 line. It will **not** claim the Stage 03 qualification, F4/F9, or Test Strategy §8.2 coverage, and a result on this machine is bound to its kernel, Podman and OpenShell versions (a patch update to any of them is a requalification event under the Engineering Standard).

If the run passes, S00.13 closes as "admitted on the pinned versions". If a step fails for a host reason, S00.13 stays open with the failure recorded and the agent proposes the smallest next decision (for example the Docker driver under the dedicated account, which the Stage Plan permits only with the same evidence, or a native alternative that needs an explicit owner decision).

## 11. Known gaps in this runbook

- Not executed. Exact flag spellings (`sandbox create`, `settings`, `rule get`) are from the documentation at `v0.1.12` and may differ; a mismatch means "stop and send the message".
- Step 5d follows the CLI source's flag list; the September run used a different harness. Any equivalent that reaches the probe's `PROBE_*` variables is fine, and the log should show what was used.
- It does not test the Docker driver, the VM driver, revocation, a crashed supervisor, DNS, IPv6, or resource limits. Those belong to Stage 03.
- The repeatable lifecycle runner the September receipt says S00.13 must supply is **not** written yet. This runbook is manual. A runner is better written after the first real run shows which commands behave as documented.
