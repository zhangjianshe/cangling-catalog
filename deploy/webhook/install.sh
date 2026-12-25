#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
INSTALL_DIR="/opt/cangling-catalog-webhook"
CONF_DIR="/etc/cangling-catalog-webhook"
SECRET_FILE="${CONF_DIR}/webhook.secret"
LOG_DIR="/var/log/cangling-catalog-webhook"

mkdir -p "$INSTALL_DIR" "$CONF_DIR" "$LOG_DIR"
chmod 700 "$CONF_DIR" "$LOG_DIR"

if [[ ! -s "$SECRET_FILE" ]]; then
  python3 -c 'import secrets; print(secrets.token_hex(32))' > "$SECRET_FILE"
  chmod 600 "$SECRET_FILE"
  echo "Generated new 256-bit HMAC secret at $SECRET_FILE"
else
  chmod 600 "$SECRET_FILE"
  echo "Preserved existing HMAC secret at $SECRET_FILE"
fi

install -m 755 "${SCRIPT_DIR}/catalog_deploy_webhook.py" "${INSTALL_DIR}/catalog_deploy_webhook.py"
install -m 644 "${SCRIPT_DIR}/cangling-catalog-webhook.service" /etc/systemd/system/cangling-catalog-webhook.service

systemctl daemon-reload
systemctl enable --now cangling-catalog-webhook.service
systemctl restart cangling-catalog-webhook.service
systemctl --no-pager --full status cangling-catalog-webhook.service | head -n 15
