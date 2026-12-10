#!/usr/bin/env bash
# S00.13 read-only host evidence collector.
#
# Records facts about the host that the S00.13 admission probe must cite:
# OS and kernel, Linux security modules, user-namespace and cgroup settings,
# group membership of the accounts that matter, container-engine sockets,
# Podman/Docker versions, and loopback listeners.
#
# It changes nothing: no installs, no sysctl writes, no service control, no
# network calls. It does not read environment variables, secret files,
# container contents or the Docker/Podman API. Every command it runs is
# printed into the output so a reviewer can see what produced each fact.
#
# Usage: collect-host.sh OUTDIR ACCOUNT [ACCOUNT...]
#   OUTDIR   new directory to create (must not exist)
#   ACCOUNT  a local account to check for root-equivalent groups, for example
#            the account that runs rikurid, Pi, model servers, and the
#            dedicated sandbox-controller account.
set -u

if [ "$#" -lt 2 ]; then
	echo "usage: $0 OUTDIR ACCOUNT [ACCOUNT...]" >&2
	exit 64
fi
out=$1
shift
if [ -e "$out" ]; then
	echo "refusing: $out already exists" >&2
	exit 73
fi
umask 077
mkdir -p "$out" || exit 73

# Groups whose members can become root or control a root-equivalent daemon.
root_equiv="root sudo admin wheel docker lxd disk adm shadow"

log="$out/commands.log"
: >"$log"

# run NAME CMD...: run a read-only command, keep stdout+stderr in NAME.txt,
# and record the command line and exit status in commands.log.
run() {
	local name=$1
	shift
	{
		printf '$ %s\n' "$*"
	} >>"$log"
	"$@" >"$out/$name.txt" 2>&1
	local rc=$?
	printf '  exit=%s -> %s.txt\n' "$rc" "$name" >>"$log"
	return 0
}

run when date -u +%Y-%m-%dT%H:%M:%SZ
run host_identity sh -c 'hostname; id'
run os_release cat /etc/os-release
run kernel uname -srvm
run kernel_cmdline cat /proc/cmdline
run lsm_active cat /sys/kernel/security/lsm
run cgroup_fs stat -fc %T /sys/fs/cgroup
run userns_sysctl sh -c 'sysctl kernel.unprivileged_userns_clone kernel.apparmor_restrict_unprivileged_userns user.max_user_namespaces 2>&1'
run apparmor_status sh -c 'aa-status --enabled 2>&1; echo "enabled-exit=$?"'
run apparmor_profiles_podman sh -c 'ls -l /etc/apparmor.d 2>&1 | grep -i -E "podman|crun|runc|openshell" || echo "no matching profile files"'
run subuid sh -c 'cat /etc/subuid 2>&1'
run subgid sh -c 'cat /etc/subgid 2>&1'
run podman_version sh -c 'command -v podman >/dev/null && podman --version || echo "podman: not installed"'
run docker_version sh -c 'command -v docker >/dev/null && docker --version || echo "docker: not installed"'
run engine_sockets sh -c 'ls -l /var/run/docker.sock /run/podman/podman.sock 2>&1'
run engine_services sh -c 'systemctl is-active docker.service docker.socket podman.socket 2>&1'
run loopback_listeners sh -c "ss -H -ltn 2>&1 | awk '{print \$4}' | sort -u"
run all_listeners_count sh -c 'ss -H -ltn 2>&1 | wc -l'
run openshell_installed sh -c 'command -v openshell openshell-gateway 2>&1; dpkg -l openshell 2>&1 | tail -n 1'

{
	echo "root-equivalent groups checked: $root_equiv"
	for acct in "$@"; do
		echo "== account: $acct"
		if ! id "$acct" >/dev/null 2>&1; then
			echo "   MISSING: no such account"
			continue
		fi
		groups=$(id -nG "$acct")
		echo "   groups: $groups"
		hit=""
		for g in $groups; do
			for r in $root_equiv; do
				[ "$g" = "$r" ] && hit="$hit $g"
			done
		done
		if [ -n "$hit" ]; then
			echo "   ROOT-EQUIVALENT GROUPS:$hit"
		else
			echo "   no root-equivalent group"
		fi
		linger=$(loginctl show-user "$acct" -p Linger 2>/dev/null || echo "Linger=unknown (not logged in)")
		echo "   $linger"
		echo "   login shell: $(getent passwd "$acct" | cut -d: -f7)"
	done
} >"$out/accounts.txt" 2>&1
echo '$ (account/group checks; see accounts.txt)' >>"$log"

# Integrity manifest, so later edits to the evidence are detectable.
(cd "$out" && sha256sum -- *.txt *.log >SHA256SUMS)

echo "wrote $out ($(find "$out" -type f | wc -l) files)"
if grep -q 'ROOT-EQUIVALENT' "$out/accounts.txt"; then
	echo "NOTE: at least one account is in a root-equivalent group; see $out/accounts.txt"
fi
exit 0
