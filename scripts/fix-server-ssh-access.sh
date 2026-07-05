#!/usr/bin/env bash
set -euo pipefail

printf 'sshd: ALL\n' > /etc/hosts.allow
: > /etc/hosts.deny

cat >/etc/ssh/sshd_config.d/99-skillmgr-access.conf <<'EOF'
PubkeyAuthentication yes
PasswordAuthentication no
PermitRootLogin yes
MaxStartups 100:30:200
LoginGraceTime 60
EOF

sshd -t
systemctl restart ssh

echo "SSH access settings updated and ssh service restarted."
