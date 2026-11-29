"""The example lab of Goblinmine/homelab-diagram (MIT) built with the Homelab verbs: the same diagram as
reference.yaml. Loops and functions work as in any Python spec; spinagram places every card, port and cable."""

from spinagram import Homelab

h = Homelab(
    "HOMELAB01",
    "My Homelab",
    date="November 2026",
    watermark="u/goblinmine",
    domain="example.com",
)
h.redact(domain=True, ssid_names=True)

h.vlan(
    "10",
    "LAN",
    subnet="10.0.10.0/24",
    color="#58a6ff",
    note="trusted · may manage the other VLANs",
)
h.vlan(
    "20",
    "DMZ",
    subnet="10.0.20.0/24",
    color="#f0883e",
    note="services · no access to LAN, GUEST or MGMT",
)
h.vlan(
    "30",
    "GUEST",
    subnet="10.0.30.0/24",
    color="#bc8cff",
    note="internet only · plus the NAS public share",
)
h.vlan(
    "40",
    "IoT",
    subnet="10.0.40.0/24",
    color="#3fb950",
    note="internet only · HA gets a few narrow holes",
)
h.vlan(
    "99",
    "MGMT",
    subnet="10.0.99.0/24",
    color="#e3b341",
    note="admin interfaces · only from LAN and VPN",
)
h.vlan(
    "vpn",
    "VPN",
    tag="WireGuard",
    subnet="10.0.50.0/24",
    color="#39c5cf",
    note="split tunnel · LAN-like access, no internet",
)
h.vlan(
    "wan",
    "WAN",
    tag="Fritzbox",
    subnet="192.168.178.0/24",
    color="#f85149",
    note="untrusted · OPNsense's uplink to the Fritzbox",
)

h.internet(note="semi-static public IPv4", down="600 Mbit/s", up="50 Mbit/s")
h.cloud("Cloudflare", icon="cloudflare", note="DNS · *.{domain} · DNS-01 wildcard cert")
h.cloud("Backblaze B2", icon="backblaze", note="offsite copy of NAS data")
h.remote("Remote access", icon="wireguard", note="phone + laptop · WireGuard VPN")

isp = h.isp(
    "FRITZ!Box",
    type="ISP router",
    model="AVM FRITZ!Box 6660 Cable",
    ip="192.168.178.1",
    os="FRITZ!OS 8.25",
    icons=["fritzbox"],
)
isp.port("cable", label="Cable", kind="coax", note="internet")
isp.port("lan1", label="2.5G")
isp.port("lan2", label="1G", note="exposed host", firewall=True)
isp.port("lan3", label="1G")
isp.port("lan4", label="1G")
isp.port("lan5", label="1G")

fw = h.firewall(
    "OPNsense",
    type="router/firewall",
    model="Lenovo thin client",
    ip="10.0.99.1",
    internal="opnsense",
    os="OPNsense 26.7",
    wan_ip=".20",
    icons=["opnsense"],
)
fw.hw("CPU", "i3-9100T", icon="glyph-cpu", sub="4 cores · 4 threads")
fw.hw("MEMORY", "12 GB DDR4", icon="glyph-ram", sub="root on ZFS")
fw.hw("NETWORK", "dual 2.5G Intel", icon="glyph-nic", sub="LACP to the switch")
fw.hw("NETWORK", "1G onboard", icon="glyph-nic", sub="WAN to the Fritzbox")
fw.service("AdGuard Home", icon="adguard-home", note="DNS for all VLANs")
fw.service("dnsmasq", icon="glyph-dhcp", note="DHCP + *.internal")
fw.service("WireGuard", icon="wireguard", note="wg0 · UDP 51820")
fw.service("Suricata IPS", icon="glyph-shield", note="outbound inspection")
fw.service("CrowdSec", icon="crowdsec", note="LAPI + pf bouncer")
fw.service("pf blocklist", icon="glyph-block", note="~2.3k bad IPs on WAN")

sw = h.switch(
    "switch",
    "MikroTik",
    model="MikroTik CRS310-8G+2S+",
    ip="10.0.99.2",
    internal="mikrotik",
    os="RouterOS 7.20",
    config="configured as pure L2 switch",
    icons=["mikrotik"],
)
sw.port("ether1", to="firewall", speed="2.5G", tagged=["10", "20", "30", "40", "99"])
sw.port("ether2", to="firewall", speed="2.5G", tagged=["10", "20", "30", "40", "99"])
sw.port("ether3", to="MADCAT", speed="2.5G", untagged="10")
sw.port("ether4", to="free", tagged=["10", "20", "40"])
sw.port("ether5", to="JetKVM", speed="100M", untagged="10")
sw.port("ether6", to="U7 Lite", speed="2.5G", untagged="99", tagged=["10", "30", "40"])
sw.port("ether7", to="SLZB-MR4", speed="100M", untagged="40")
sw.port("ether8", to="rescue", untagged="99")
sw.port("sfpp1", to="MADCAT", speed="10G", untagged="10")
sw.port("sfpp2", to="terra", speed="10G", tagged=["10", "20", "40", "99"])

h.device(
    "madcat",
    "MADCAT",
    type="workstation",
    model="Gaming PC",
    ip="10.0.10.30 / .31",
    internal="madcat",
    os="CachyOS + Windows 11",
    icons=["cachyos", "microsoft-windows"],
    vlan="10",
)
h.device(
    "jetkvm",
    "JetKVM",
    type="IP-KVM",
    model="JetKVM",
    ip="10.0.10.11",
    internal="jetkvm",
    icons=["jetkvm"],
    vlan="10",
    console="terra",
)
h.device(
    "ap",
    "U7 Lite",
    type="access point",
    model="UniFi U7 Lite · Wi-Fi 7",
    ip="10.0.99.62",
    internal="u7lite",
    icons=["unifi"],
    vlan="99",
    trunk=True,
)
h.device(
    "slzb",
    "SLZB-MR4",
    type="coordinator",
    model="SMLIGHT SLZB-MR4 · Zigbee + Thread",
    ip="10.0.40.20",
    internal="slzb-mr4",
    icons=["glyph-antenna"],
    vlan="40",
)
h.ssid("Home", vlan="10", redacted="Home")
h.ssid("Guest", vlan="30", redacted="Guest")
h.ssid("IoT", vlan="40", redacted="IoT")

h.forward("80, 443", "Traefik", proto="TCP/UDP", what="every *.{domain} site")
h.forward("22", "Forgejo", what="git over SSH (→ :2222)")
h.forward("1024", "TrueNAS", what="key-only SFTP backups")
h.forward("51820", "WireGuard", proto="UDP", what="remote access VPN")
h.forward("64001", "qBittorrent", proto="TCP/UDP", what="incoming peers")
h.forward(
    "2022, 25560-70, …", "Pelican Wings", proto="TCP/UDP", what="game servers + SFTP"
)

srv = h.server(
    "terra",
    "terra",
    model="Proxmox Server",
    ip="10.0.10.20",
    internal="terra",
    os="Proxmox VE 9.2",
    icons=["proxmox"],
)
srv.hw("CPU", "Ryzen 9 9900X", icon="glyph-cpu", sub="12 cores · 24 threads")
srv.hw("MEMORY", "64 GB DDR5", icon="glyph-ram", sub="~60 GB usable")
srv.hw("GPU", "Radeon iGPU", icon="glyph-gpu", sub="passthrough → Jellyfin (CT 152)")
srv.hw("NETWORK", "ConnectX-3 10G", icon="glyph-nic", sub="SFP+ · VLAN-aware bridge")
srv.hw("SSD", "Samsung 980 500 GB", icon="glyph-ssd", sub="NVMe · Proxmox OS")
srv.hw("SSD", "Crucial P5 Plus 2 TB", icon="glyph-ssd", sub="NVMe · guest disks")
srv.hw(
    "HDD",
    "7× Seagate Exos 16 TB",
    icon="glyph-hdd",
    sub="SAS + SATA · passthrough → TrueNAS",
)
srv.hw(
    "SSD",
    "Samsung 970 EVO Plus 1 TB",
    icon="glyph-ssd",
    sub="NVMe · passthrough → TrueNAS",
)
srv.hw(
    "SSD", "Samsung 470 128 GB", icon="glyph-ssd", sub="SATA · passthrough → TrueNAS"
)
srv.hw("SSD", "SK hynix 256 GB", icon="glyph-ssd", sub="SATA · passthrough → TrueNAS")
g = srv.guest(
    "133",
    "TrueNAS SCALE",
    kind="VM",
    icons=["truenas-scale"],
    note="VM 133 · 6 vCPU · 16 GB",
    ip="10.0.10.10",
    vlan="10",
    internal="truenas",
    footer="hourly snapshots · important datasets synced to Backblaze B2",
)
pool = g.pool(
    "Vault",
    layout="7 HDD + 2 SSD",
    used="48 % used · 44.2 TiB free · 85.6 TiB usable",
    pct=48.0,
)
pool.disks(
    "hdd", 7, label="data · RAIDZ1", sub="7× Seagate Exos 16 TB", sub2="1 disk may fail"
)
pool.disks(
    "ssd",
    2,
    label="special vdev · mirror",
    sub="Samsung 470 + SK hynix",
    sub2="metadata · 22 / 118 GiB used",
)
pool = g.pool(
    "FasterBoy",
    layout="1 NVMe",
    used="5 % used · 857 GiB free · 903 GiB usable",
    pct=5.0,
)
pool.disks(
    "nvme",
    1,
    label="data · single disk",
    sub="Samsung 970 EVO Plus 1 TB",
    sub2="no redundancy",
)
srv.guest(
    "106",
    "Home Assistant OS",
    kind="VM",
    icons=["home-assistant"],
    note="VM 106 · 2 vCPU · 4 GB",
    ip="10.0.40.2",
    vlan="40",
    host="ha",
    addons=["zigbee2mqtt", "mosquitto", "thread", "matter", "esphome"],
    addons_text="Z2M · MQTT · OTBR · Matter · ESPHome",
)
srv.guest(
    "129",
    "UniFi OS Server",
    icons=["unifi"],
    note="CT 129 · manages the U7 Lite",
    ip="10.0.99.53",
    vlan="99",
    internal="unifi",
)
srv.guest(
    "138",
    "BlissOS",
    kind="VM",
    icons=["android"],
    note="VM 138 · WhatsApp for Matrix",
    ip="10.0.10.155",
    vlan="10",
    internal="generic-android-x86-64",
    badge="whatsapp",
)
zone = srv.zone(
    "20", note="one unprivileged LXC per service · web apps behind Traefik (CT 149)"
)
group = zone.group("Edge & security")
g = group.guest(
    "149",
    "Edge stack",
    icons=["traefik", "authentik"],
    note="reverse proxy · SSO · security",
    ip=".49",
    docker=True,
)
g.app("Traefik", icon="traefik", host="traefik")
g.app("authentik", icon="authentik", host="auth")
g.app("LDAP outpost", icon="authentik", note="LDAPS for Jellyfin")
g.app("CrowdSec", icon="crowdsec", note="agent + AppSec WAF")
g.app("Alloy", icon="alloy", note="access logs → Loki")
group = zone.group("Monitoring")
group.guest(
    "102",
    "Grafana",
    icons=["grafana"],
    note="dashboards",
    host="grafana",
    exposure="local",
)
group.guest(
    "113",
    "Prometheus",
    icons=["prometheus"],
    note="Traefik metrics",
    internal="prometheus",
)
group.guest("116", "Loki", icons=["loki"], note="logs via Alloy", internal="loki")
group.guest(
    "120",
    "OpenSpeedTest",
    icons=["openspeedtest"],
    note="patched upload test",
    host="speedtest",
)
group = zone.group("Media & photos")
g = group.guest("152", "Jellyfin", icons=["jellyfin"], note="streaming (iGPU) + stats")
g.app("Jellyfin", icon="jellyfin", host="jellyfin")
g.app("Jellystat", icon="jellystat", host="jellystat")
group.guest(
    "153", "Seerr", icons=["seerr"], note="movie & series requests", host="seerr"
)
g = group.guest(
    "154",
    "*arr stack",
    icons=["sonarr", "radarr", "prowlarr", "bazarr"],
    note="one CT, one Docker container per app",
    ip=".54",
    docker=True,
)
g.app("Sonarr", icon="sonarr", host="sonarr")
g.app("Sonarr-Ani", icon="sonarr", host="sonarr-ani")
g.app("Radarr", icon="radarr", host="radarr")
g.app("Prowlarr", icon="prowlarr", host="prowlarr")
g.app("Bazarr", icon="bazarr", host="bazarr")
group.guest(
    "140", "qBittorrent", icons=["qbittorrent"], note="VueTorrent UI", host="torrent"
)
group.guest(
    "130",
    "MeTube",
    icons=["metube"],
    note="YouTube downloader",
    host="yt",
    exposure="local",
)
group.guest(
    "158", "Immich", icons=["immich"], note="photo library", ip=".58", host="immich"
)
group = zone.group("Productivity")
group.guest(
    "111",
    "Paperless-ngx",
    icons=["paperless-ngx"],
    note="scanned documents",
    host="paperless",
)
group.guest("125", "Stirling PDF", icons=["stirling-pdf"], note="PDF tools", host="pdf")
group.guest("132", "Tandoor", icons=["tandoor-recipes"], note="recipes", host="food")
group.guest(
    "103", "Actual Budget", icons=["actual-budget"], note="finances", host="actual"
)
g = group.guest("134", "Open WebUI", icons=["open-webui", "ollama"], note="local AI")
g.app("Open WebUI", icon="open-webui", host="ai")
g.app("Ollama", icon="ollama", note="local models")
group = zone.group("Gaming")
group.guest(
    "100",
    "Pelican Panel",
    icons=["pelican-panel"],
    note="game server panel",
    host="pelican",
)
group.guest(
    "101",
    "Pelican Wings",
    icons=["pelican-panel"],
    note="node2 · runs all game servers",
    host="node2",
)
group = zone.group("Dev")
group.guest(
    "131", "Forgejo", icons=["forgejo"], note="git · SSH on public :22", host="git"
)
group.guest(
    "119",
    "Forgejo runner",
    icons=["forgejo"],
    note="CI / Actions",
    internal="forgejo-runner",
)
group.guest(
    "118", "Penpot", icons=["penpot"], note="design & prototyping", host="penpot"
)
group = zone.group("Chat")
g = group.guest("142", "Matrix", icons=["matrix"], note="chat server")
g.app("Synapse", icon="matrix", host="matrix")
g.app("Cinny", icon="cinny", note="web client (same host)")
g.app("synapse-admin", icon="matrix", note="/admin · LAN only")
g = group.guest(
    "117",
    "mautrix bridges",
    icons=["matrix", "whatsapp"],
    note="chat bridges → Matrix",
    docker=True,
)
g.app("WhatsApp", icon="whatsapp", note="mautrix-whatsapp")
g.app("Signal", icon="signal", note="mautrix-signal")
g.app("Discord", icon="discord", note="mautrix-discord")

flow = h.flow(
    "Media pipeline",
    note="how a request ends up in Jellyfin",
    rows=[
        ["seerr", "arrs", "prowlarr"],
        ["jellyfin", None, "qbit"],
        ["media", None, "torrents"],
    ],
)
flow.node(
    "seerr", "Seerr", icon="seerr", ct="153", ip=".153", sub="requests", host="seerr"
)
flow.node(
    "prowlarr",
    "Prowlarr",
    icon="prowlarr",
    ct="154",
    ip=".54",
    sub="indexers",
    host="prowlarr",
)
flow.node(
    "jellyfin",
    "Jellyfin",
    icon="jellyfin",
    ct="152",
    ip=".152",
    sub="streams · iGPU",
    host="jellyfin",
)
flow.node(
    "qbit",
    "qBittorrent",
    icon="qbittorrent",
    ct="140",
    ip=".140",
    sub="downloads",
    host="torrent",
)
stack = flow.stack("arrs", ct="154")
stack.node("sonarr", "Sonarr", icon="sonarr", ip=".54", host="sonarr")
stack.node("sonarr-ani", "Sonarr-Ani", icon="sonarr", ip=".54", host="sonarr-ani")
stack.node("radarr", "Radarr", icon="radarr", ip=".54", host="radarr")
flow.share(
    "media",
    "Media share",
    pool="Vault · 35.6 / 85.6 TiB used",
    mounts="CT 152 · 154",
    badge="TrueNAS SMB",
)
flow.share(
    "torrents",
    "Torrents share",
    pool="FasterBoy · 38 / 903 GiB used",
    mounts="CT 140 · 154 · 130",
    badge="TrueNAS SMB",
)
flow.edge("seerr -> arrs: request")
flow.edge("prowlarr -> arrs: indexers")
flow.edge("arrs -> qbit: torrent")
flow.edge("qbit -> torrents: download")
flow.edge("torrents -> arrs: pick up when done")
flow.edge("arrs -> media: copy + rename")
flow.edge("media -> jellyfin: library")
flow.edge("jellyfin -> seerr: available")
