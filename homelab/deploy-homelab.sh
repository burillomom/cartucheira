#!/usr/bin/env bash
set -euo pipefail

TARGET="${1:-user@homelab}"
REMOTE_DIR="~/cartucheira-server"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

echo "🚀 Enviando Cartucheira Homelab Server para ${TARGET}:${REMOTE_DIR}..."
ssh "$TARGET" "mkdir -p ${REMOTE_DIR}"
rsync -az --delete \
  --exclude '.venv' \
  --exclude '__pycache__' \
  --exclude '*.db*' \
  --exclude '.env' \
  "${SCRIPT_DIR}/" "${TARGET}:${REMOTE_DIR}/"

echo "🐳 Subindo container Docker no homelab..."
ssh "$TARGET" "cd ${REMOTE_DIR} && ([ -f .env ] || cp .env.example .env) && docker compose up -d --build"

echo ""
echo "✅ Pronto! Acesse no navegador ou celular (via Tailscale):"
echo "   http://${TARGET#*@}:8770"
echo "   (Edite ~/cartucheira-server/.env no homelab se quiser definir CARTUCHEIRA_TOKEN ou ALERT_WEBHOOK_URL)"
