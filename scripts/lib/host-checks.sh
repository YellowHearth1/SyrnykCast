# shellcheck shell=bash
# Checks of the computer a site is installed on, usually a rented VPS (requirement В-756). Shared
# by deploy/container/start.sh and scripts/check-host.sh. The verdict functions are pure: they
# take facts as arguments and print one word, so tests can feed them any computer. The callers
# turn a verdict into plain words and a ready command.

# RAM and swap together, in MiB, that a release build of the server needs. Measured on 14.12.2026
# with two jobs, as on a 2-vCPU VPS: the largest compiler process (the syrnykcast crate itself)
# held 2.7 GiB. The linker and the system were not measured, hence the room above that.
readonly HOST_BUILD_MEMORY_MIB=4096
# Free disk, in GiB, for a release build of the regular program: the build folder took 1.3 GiB on
# 14.12.2026, the downloaded crates and the Rust toolchain take about as much again.
readonly HOST_BUILD_DISK_GIB=4

# The value of a /proc/meminfo field in kB; $2 is another file in that format.
host_meminfo_kb() {
  awk -v field="$1:" '$1 == field { print $2; found = 1; exit } END { if (!found) print 0 }' "${2:-/proc/meminfo}"
}

# Prints "enough", or "short N" where N is the whole GiB of swap that would make up the
# difference (at least 1). $1 is the RAM and $2 the swap, both in kB.
host_memory_verdict() {
  local total_mib=$((($1 + $2) / 1024))
  if ((total_mib >= HOST_BUILD_MEMORY_MIB)); then
    printf 'enough'
  else
    printf 'short %d' $(((HOST_BUILD_MEMORY_MIB - total_mib + 1023) / 1024))
  fi
}

# True when $1 kB of free disk is enough for a release build.
host_disk_enough() {
  (($1 >= HOST_BUILD_DISK_GIB * 1024 * 1024))
}

# Addresses that cannot be reached from the internet: 0/8, 10/8, 127/8, 169.254/16, 172.16/12,
# 192.168/16 and the provider-side 100.64/10 (CGNAT).
host_private_ipv4() {
  [[ $1 =~ ^(0\.|10\.|127\.|192\.168\.|169\.254\.|172\.(1[6-9]|2[0-9]|3[01])\.|100\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])\.) ]]
}

# The public IPv4 addresses of this computer's own network interfaces, one per line. A VPS
# usually has its address there; behind a router or a provider's 1:1 NAT there is none.
host_public_ipv4s() {
  local address
  command -v ip >/dev/null || return 0
  for address in $(ip -4 -o addr show scope global 2>/dev/null | awk '{ sub(/\/.*/, "", $4); print $4 }'); do
    host_private_ipv4 "$address" || printf '%s\n' "$address"
  done
}

# Where the domain's A records lead. $1: the addresses the domain resolves to, $2: this
# computer's public addresses (both separated by spaces or new lines). Prints:
#   none       the domain has no A record yet
#   private    a record holds an address the internet cannot reach
#   here       a record holds one of this computer's public addresses
#   elsewhere  this computer has a public address, and no record holds it
#   unknown    this computer sees no public address of its own, so it cannot tell
host_domain_verdict() {
  local resolved=$1 own=$2 address mine
  if [[ -z ${resolved//[[:space:]]/} ]]; then printf 'none'; return 0; fi
  for address in $resolved; do
    if host_private_ipv4 "$address"; then printf 'private'; return 0; fi
  done
  if [[ -z ${own//[[:space:]]/} ]]; then printf 'unknown'; return 0; fi
  for address in $resolved; do
    for mine in $own; do
      if [[ $address == "$mine" ]]; then printf 'here'; return 0; fi
    done
  done
  printf 'elsewhere'
}

# The firewall that filters this computer's incoming connections: ufw, firewalld or none. Both
# are read without root: ufw keeps its switch in a readable file, firewalld runs as a process.
host_firewall() {
  if [[ -r /etc/ufw/ufw.conf ]] && grep -qiE '^ENABLED=yes' /etc/ufw/ufw.conf; then
    printf 'ufw'
  elif pgrep -x firewalld >/dev/null 2>&1; then
    printf 'firewalld'
  else
    printf 'none'
  fi
}

# True when a video card the server could encode with is visible: a render node of the kernel's
# graphics drivers or an NVIDIA device. Without one, lighter qualities cost the processor alone.
host_has_gpu() {
  compgen -G '/dev/dri/renderD*' >/dev/null || [[ -e /dev/nvidia0 ]]
}

# The commands that add a swap file of $1 GiB and keep it after a reboot, one per line.
host_swap_commands() {
  printf '%s\n' \
    "sudo fallocate -l ${1}G /swapfile" \
    'sudo chmod 600 /swapfile' \
    'sudo mkswap /swapfile' \
    'sudo swapon /swapfile' \
    "echo '/swapfile none swap defaults 0 0' | sudo tee -a /etc/fstab"
}

# The commands that open the site's ports in firewalld; $1 is the video port, UDP and, for
# viewers whose network blocks UDP, TCP.
host_firewalld_commands() {
  printf '%s\n' \
    "sudo firewall-cmd --permanent --add-port=80/tcp --add-port=443/tcp --add-port=$1/udp --add-port=$1/tcp" \
    'sudo firewall-cmd --reload'
}
