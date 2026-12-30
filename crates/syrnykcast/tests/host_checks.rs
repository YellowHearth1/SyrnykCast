//! The checks of the computer a site is installed on (В-756), `scripts/lib/host-checks.sh`, fed
//! with made-up computers through bash, and the two scripts that use them.

#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::path::PathBuf;
use std::process::{Command, Output};

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs `script` in bash after loading the library and returns what it printed.
fn with_library(script: &str) -> String {
    let library = repository().join("scripts/lib/host-checks.sh");
    let output = Command::new("bash")
        .arg("-c")
        .arg(format!("set -eu; source '{}'; {script}", library.display()))
        .output()
        .expect("bash runs");
    assert!(
        output.status.success(),
        "{script}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("UTF-8")
}

fn run(script: &str, args: &[&str]) -> Output {
    Command::new("bash")
        .arg(repository().join(script))
        .args(args)
        .output()
        .expect("bash runs")
}

const GIB_KB: u64 = 1024 * 1024;

#[test]
fn a_small_vps_is_told_how_much_swap_to_add() {
    let verdict =
        |memory: u64, swap: u64| with_library(&format!("host_memory_verdict {memory} {swap}"));
    assert_eq!(verdict(4 * GIB_KB, 0), "enough");
    assert_eq!(verdict(2 * GIB_KB, 2 * GIB_KB), "enough", "swap counts too");
    assert_eq!(verdict(GIB_KB, 0), "short 3");
    assert_eq!(
        verdict(2 * GIB_KB, GIB_KB / 2),
        "short 2",
        "rounded up to a whole GiB"
    );
    assert_eq!(
        verdict(4 * GIB_KB - 1024, 0),
        "short 1",
        "even one MiB short asks for 1 GiB"
    );
}

#[test]
fn memory_is_read_from_meminfo() {
    let meminfo = r"<(printf 'MemTotal:        2014332 kB\nMemFree:          112000 kB\nSwapTotal:             0 kB\n')";
    let field = |name: &str| with_library(&format!("host_meminfo_kb {name} {meminfo}"));
    assert_eq!(field("MemTotal").trim(), "2014332");
    assert_eq!(field("SwapTotal").trim(), "0");
    assert_eq!(field("Missing").trim(), "0");
}

#[test]
fn the_domain_is_compared_with_this_computer() {
    let verdict = |resolved: &str, own: &str| {
        with_library(&format!("host_domain_verdict '{resolved}' '{own}'"))
    };
    assert_eq!(verdict("", "9.9.9.9"), "none");
    assert_eq!(verdict("192.168.1.10", "9.9.9.9"), "private");
    assert_eq!(
        verdict("100.72.1.5", ""),
        "private",
        "a provider-side CGNAT address"
    );
    assert_eq!(verdict("9.9.9.9", "9.9.9.9"), "here");
    assert_eq!(
        verdict("149.112.112.112\n9.9.9.9", "9.9.9.9"),
        "here",
        "any of several records"
    );
    assert_eq!(verdict("149.112.112.112", "9.9.9.9"), "elsewhere");
    assert_eq!(
        verdict("149.112.112.112", ""),
        "unknown",
        "behind a router or 1:1 NAT"
    );
}

#[test]
fn only_addresses_from_the_internet_count_as_public() {
    for private in [
        "10.0.0.5",
        "127.0.0.1",
        "172.20.1.1",
        "192.168.1.10",
        "169.254.3.4",
        "100.64.0.1",
        "100.127.255.1",
        "0.0.0.0",
    ] {
        assert_eq!(
            with_library(&format!("host_private_ipv4 {private} && echo private")).trim(),
            "private",
            "{private}"
        );
    }
    for public in ["9.9.9.9", "172.32.0.1", "100.128.0.1", "149.112.112.112"] {
        assert_eq!(
            with_library(&format!("host_private_ipv4 {public} || echo public")).trim(),
            "public",
            "{public}"
        );
    }
}

#[test]
fn ready_commands_add_swap_and_open_firewalld() {
    let swap = with_library("host_swap_commands 3");
    assert_eq!(
        swap.lines().collect::<Vec<_>>(),
        [
            "sudo fallocate -l 3G /swapfile",
            "sudo chmod 600 /swapfile",
            "sudo mkswap /swapfile",
            "sudo swapon /swapfile",
            "echo '/swapfile none swap defaults 0 0' | sudo tee -a /etc/fstab",
        ]
    );
    let firewalld = with_library("host_firewalld_commands 8190");
    assert!(firewalld.contains("--add-port=80/tcp --add-port=443/tcp --add-port=8190/udp"));
    assert!(firewalld.contains("sudo firewall-cmd --reload"));
    assert_eq!(
        with_library("host_disk_enough $((4 * 1024 * 1024)) && echo enough").trim(),
        "enough"
    );
    assert_eq!(
        with_library("host_disk_enough $((4 * 1024 * 1024 - 1)) || echo short").trim(),
        "short"
    );
}

#[test]
fn the_scripts_explain_their_options() {
    let docker = run("deploy/container/start.sh", &["--help"]);
    assert!(docker.status.success());
    assert!(String::from_utf8_lossy(&docker.stdout).contains("--no-memory-check"));
    let host = run("scripts/check-host.sh", &["--help"]);
    assert!(host.status.success());
    assert!(String::from_utf8_lossy(&host.stdout).contains("--domain DOMAIN"));
    let wrong = run("scripts/check-host.sh", &["--media-port", "port"]);
    assert_eq!(
        wrong.status.code(),
        Some(2),
        "a wrong option stops before any check"
    );
}

/// Runs `script` with the port checks of `start.sh` and an `ss` that knows only the ports in `busy`,
/// such as `t:80` for TCP and `u:8189` for UDP.
fn with_ports(busy: &str, script: &str) -> String {
    let start = std::fs::read_to_string(repository().join("deploy/container/start.sh")).unwrap();
    let from = start.find("tcp_busy() {").expect("the port checks");
    let to = start.find("check_ports() {").expect("the end of them");
    let output = Command::new("bash")
        .arg("-c")
        .arg(format!(
            r#"set -eu; PORT_TRIES=5
            ss() {{ case " {busy} " in *" ${{1:3:1}}:${{2##*:}} "*) echo busy ;; esac; }}
            {}
            {script}"#,
            &start[from..to]
        ))
        .output()
        .expect("bash runs");
    String::from_utf8(output.stdout).expect("UTF-8")
}

#[test]
fn the_video_port_is_free_only_when_both_udp_and_tcp_are() {
    let next = |busy: &str| with_ports(busy, "free_port video 8189 || printf none");
    assert_eq!(next(""), "8189");
    assert_eq!(next("u:8189"), "8190");
    assert_eq!(
        next("t:8189 u:8190"),
        "8191",
        "Docker publishes the port over TCP too"
    );
    assert_eq!(next("t:8189 t:8190 t:8191 t:8192 t:8193"), "none");
    assert_eq!(with_ports("t:8081", "free_port tcp 8081"), "8082");
}

#[test]
fn the_containers_publish_the_video_both_ways_and_name_the_ports_for_rtmp() {
    let video = "${SYRNYKCAST_MEDIA_PORT:-8189}:${SYRNYKCAST_MEDIA_PORT:-8189}";
    for file in ["compose.yaml", "existing-stack.compose.yaml"] {
        let text =
            std::fs::read_to_string(repository().join("deploy/container").join(file)).unwrap();
        for way in ["udp", "tcp"] {
            assert!(
                text.contains(&format!("- \"{video}/{way}\"")),
                "{file} {way}"
            );
        }
        // Closed until the streamer opens them in the panel; the guide says to remove the «#».
        for port in [1935, 1936] {
            assert!(
                text.contains(&format!("# - \"{port}:{port}/tcp\"")),
                "{file} {port}"
            );
        }
    }
    let quadlet =
        std::fs::read_to_string(repository().join("deploy/container/syrnykcast.container"))
            .unwrap();
    assert!(quadlet.contains("# PublishPort=1935:1935/tcp"));
    for guide in ["obs.md", "obs.uk.md"] {
        let text = std::fs::read_to_string(repository().join("docs/guide").join(guide)).unwrap();
        assert!(
            text.contains("compose.yaml") && text.contains("1935"),
            "{guide}"
        );
    }
}
